use crate::app::*;
use crate::erased::Runs;
use crate::node::*;
use crate::rng::Rng;
use crate::shell::{Shell, ShellMsg};
use crate::store::{Kv, Store};
use crate::types::*;
use serde_json::Value;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone)]
pub enum Root<M> {
    App(M),
    Shell(ShellMsg),
}

pub enum Out<M> {
    Ready,

    Error(Fault),
    Effect(Effect<M>),

    Restart,
}

pub enum Phase<A> {
    Idle,
    Loading,
    Fail(Fault),
    Live(Box<A>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PackWanted {
    pub name: String,
    pub given: Option<PackRef>,
}

pub type Make<A> = fn(&mut Cx<<A as Runs>::Msg>, Option<Value>) -> Result<A, Fault>;

pub struct Engine<A: Runs> {
    meta: Meta,
    make: Make<A>,
    pub phase: Phase<A>,
    pub shell: Shell,
    kv: Rc<dyn Kv>,
    config: Config,
    env: Option<Rc<Env>>,
    store: Option<Store>,
    rng: Rng,
    ids: Rc<Cell<u32>>,
    saved: String,
    pub offset_min: f64,
    pub still: bool,
    pub reach: Rc<Reach>,
    pub width: f32,
    wrong: Option<Fault>,
}

type R<A> = Root<<A as Runs>::Msg>;
type Outs<A> = Vec<Out<R<A>>>;

impl<A: Applet> Engine<A> {
    pub fn new(kv: Rc<dyn Kv>, seed: u64) -> Self {
        Self::with(A::META, A::init, kv, seed)
    }
}

impl<A: Runs> Engine<A> {
    pub fn with(meta: Meta, make: Make<A>, kv: Rc<dyn Kv>, seed: u64) -> Self {
        Engine {
            meta,
            make,
            phase: Phase::Idle,
            shell: Shell::default(),
            kv,
            config: Config::default(),
            env: None,
            store: None,
            rng: Rng::new(seed),
            ids: Rc::new(Cell::new(0)),
            saved: String::new(),
            offset_min: 0.0,
            still: false,
            reach: Rc::default(),
            width: 720.0,
            wrong: None,
        }
    }

    pub fn env(&self) -> Option<&Rc<Env>> {
        self.env.as_ref()
    }
    pub fn store(&self) -> Option<&Store> {
        self.store.as_ref()
    }
    pub fn config(&self) -> &Config {
        &self.config
    }
    pub fn app(&self) -> Option<&A> {
        match &self.phase {
            Phase::Live(a) => Some(a),
            _ => None,
        }
    }

    pub fn configure(&mut self, json: &str) -> (Vec<PackWanted>, Outs<A>) {
        self.save();
        match Config::parse(json) {
            Err(f) => {
                self.store.get_or_insert_with(|| Store::new(self.kv.clone(), "guest", self.meta.slug));
                self.wrong = Some(f.clone());
                (vec![], self.fail(f))
            }
            Ok(c) => {
                self.wrong = None;
                self.config = c;
                (self.load(), vec![])
            }
        }
    }

    pub fn load(&mut self) -> Vec<PackWanted> {
        if let Some(f) = &self.wrong {
            self.phase = Phase::Fail(f.clone());
            return vec![];
        }
        self.phase = Phase::Loading;
        self.env = None;
        if let Some(s) = self.config.seed {
            self.rng = Rng::new(s);
        }
        let store = Store::new(self.kv.clone(), &self.config.learner_id, self.meta.slug);
        self.shell.begin(&store, &self.config);
        self.store = Some(store);
        let mut names: Vec<&str> = vec!["lexicon"];
        if self.config.vocab.is_none() {
            names.push("vocab");
        }
        for p in self.meta.packs {
            if !names.contains(p) {
                names.push(p);
            }
        }
        names.into_iter().map(|n| PackWanted { name: n.into(), given: self.config.packs.get(n).cloned() }).collect()
    }

    pub fn start(&mut self, packs: Result<BTreeMap<String, Rc<str>>, Fault>, now: f64) -> Outs<A> {
        let chosen = self.shell.prefs.lesson;
        let built = packs.and_then(|p| Env::new(self.meta, self.config.clone(), p, self.reach.clone(), chosen));
        let env = match built {
            Ok(e) => Rc::new(e),
            Err(f) => return self.fail(f),
        };
        let saved = self.store.as_ref().and_then(Store::own);
        let same_words = env.book.is_none() || saved.as_ref().is_some_and(|s| s[WORDS] == env.words_key());
        let saved = match &self.store {
            Some(store) if !same_words => saved.filter(Value::is_object).map(|s| round_of(&env.words_key(), s, store)),
            _ => saved,
        };
        self.saved = saved.as_ref().map(Value::to_string).unwrap_or_default();
        self.env = Some(env);
        let mut out = vec![Out::Ready];
        out.extend(self.begin(saved, now));
        out
    }

    fn begin(&mut self, saved: Option<Value>, now: f64) -> Outs<A> {
        let mut cx = self.cx(now);
        match (self.make)(&mut cx, saved) {
            Ok(a) => {
                self.phase = Phase::Live(Box::new(a));
                self.finish(cx)
            }
            Err(f) => self.fail(f),
        }
    }

    fn words_from(&mut self, lesson: u8, now: f64) -> Outs<A> {
        let (Some(env), Some(store), Phase::Live(a)) = (&self.env, &self.store, &self.phase) else { return vec![] };
        let saved = without_the_round(a.save());
        self.shell.prefs.lesson = Some(lesson);
        store.set_prefs(self.shell.prefs);
        self.env = Some(Rc::new(env.with_lesson(lesson)));
        self.begin(Some(saved), now)
    }

    fn fail(&mut self, f: Fault) -> Outs<A> {
        self.phase = Phase::Fail(f.clone());
        vec![Out::Error(f)]
    }

    fn cx(&self, now: f64) -> Cx<A::Msg> {
        let env = self.env.clone().expect("an applet runs only after its packs are loaded");
        let store = self.store.clone().expect("the store is made before loading");
        let mut cx = Cx::new(env, store, now, self.rng.clone(), self.ids.clone());
        cx.offset_min = self.offset_min;
        cx.online = self.reach.online();
        cx.still = self.still;
        cx.ruby = self.shell.ruby();
        cx
    }

    fn finish(&mut self, mut cx: Cx<A::Msg>) -> Outs<A> {
        self.rng = cx.rng.clone();
        let wrap: Rc<dyn Fn(A::Msg) -> R<A>> = Rc::new(Root::App);
        let mut out = Vec::new();
        let mut lesson = None;
        for e in cx.take() {
            match e {
                Effect::Fail(f) => out.extend(self.fail(f)),
                Effect::Report(f) => out.push(Out::Error(f)),
                Effect::Announce(s) => self.shell.announce(s),
                Effect::Sfx(_) | Effect::Buzz(_) if !self.shell.prefs.sound => {}
                Effect::Fx(_) if self.still => {}
                Effect::WordsFrom(n) => lesson = Some(n),
                e => out.push(Out::Effect(e.map(&wrap))),
            }
        }
        if let Some(n) = lesson {
            out.extend(self.words_from(n, cx.now));
        }
        out
    }

    fn with_app(&mut self, now: f64, f: impl FnOnce(&mut A, &mut Cx<A::Msg>)) -> Outs<A> {
        let Phase::Live(_) = self.phase else { return vec![] };
        let mut cx = self.cx(now);
        if let Phase::Live(a) = &mut self.phase {
            f(a, &mut cx);
        }
        self.finish(cx)
    }

    pub fn send(&mut self, m: R<A>, now: f64) -> Outs<A> {
        match m {
            Root::App(m) => self.with_app(now, |a, cx| a.update(m, cx)),
            Root::Shell(m) => {
                if let ShellMsg::Look(ruby, theme) = m {
                    self.config.ruby = ruby.or(self.config.ruby);
                    self.config.theme = theme.or(self.config.theme);
                }
                let Some(store) = self.store.clone() else { return vec![] };
                let env = self.env.clone();
                let did = self.shell.update(m, &store, env.as_deref(), now);
                let mut out: Outs<A> = did.effects.into_iter().map(Out::Effect).collect();
                if let Some(ev) = did.card {
                    out.extend(self.with_app(now, |a, cx| a.card(&ev, cx)));
                }
                if did.erase {
                    self.phase = Phase::Loading;
                    self.saved.clear();
                    store.clear_own();
                }
                if did.reload {
                    self.phase = Phase::Loading;
                }
                if did.erase || did.reload {
                    out.push(Out::Restart);
                }
                out
            }
        }
    }

    pub fn animating(&self) -> bool {
        self.app().is_some_and(A::animating)
    }
    pub fn tick(&mut self, now: f64) -> Outs<A> {
        self.with_app(now, A::tick)
    }

    pub fn store_changed(&mut self, now: f64) -> Outs<A> {
        if let Some(s) = &self.store {
            s.refresh();
        }
        self.with_app(now, A::store_changed)
    }

    pub fn state(&self) -> &'static str {
        match &self.phase {
            Phase::Idle => "idle",
            Phase::Loading => "loading",
            Phase::Fail(_) => "error",
            Phase::Live(a) => a.state(),
        }
    }

    pub fn save(&mut self) -> bool {
        let (Phase::Live(a), Some(store)) = (&self.phase, &self.store) else { return false };
        let mut kept = a.save();
        if let (Some(env), Value::Object(m)) = (self.env.as_ref().filter(|e| e.book.is_some()), &mut kept) {
            m.insert(WORDS.into(), env.words_key().into());
        }
        let raw = kept.to_string();
        if raw == self.saved {
            return false;
        }
        store.set_own(&raw);
        self.saved = raw;
        true
    }

    pub fn view(&self, now: f64) -> Node<R<A>> {
        let body = match (&self.phase, &self.env, &self.store) {
            (Phase::Live(a), Some(env), Some(store)) => {
                let vx = Vx {
                    env,
                    store,
                    now,
                    offset_min: self.offset_min,
                    ruby: self.shell.ruby(),
                    prefs: self.shell.prefs,
                    picked: self.shell.picked.as_deref(),
                    still: self.still,
                    online: self.reach.online(),
                    width: self.width,
                    notes: store.words(),
                };
                a.view(&vx)
            }
            (Phase::Fail(f), _, _) => crate::shell::error_view(f).map(Root::Shell),
            _ => crate::shell::loading_view().map(Root::Shell),
        };
        let mut n = self.shell.view(&self.meta, self.env.as_deref(), self.store.as_ref(), body, self.width);
        if let Some(p) = &self.shell.picked {
            mark_picked(&mut n, p);
        }
        if self.reach.loading() {
            hold(&mut n);
        }
        n
    }

    pub fn route(&self, tree: &Node<R<A>>, path: &[usize], kind: On, ev: &Event) -> Vec<R<A>> {
        let chain = chain(tree, path);
        let is_here = |p: &&str| find(tree, &|e| e.get("data-drag") == Some(*p)).is_some();
        let picked = self.shell.picked.as_deref().filter(is_here);
        match kind {
            On::Click => click(&chain, picked, ev),
            On::Key => {
                if let Some(m) = key(&chain, ev) {
                    return vec![m];
                }
                if ev.key == "Escape" && !self.shell.is_calm() {
                    return vec![Root::Shell(ShellMsg::Escape)];
                }
                let target = chain.last();
                let bar_or_enter = (ev.key == "Enter" || ev.key == " ") && !ev.command && !ev.repeat;
                if let (true, Some(e)) = (bar_or_enter, target) {
                    let tile = ev.key == " " && e.get("data-drag").is_some() && !e.is_disabled();

                    let place = picked.is_some() && e.get("data-zone").is_some() && !e.is_pressable();
                    match (tile, picked) {
                        (true, None) => return vec![Root::Shell(ShellMsg::Pick(e.get("data-drag").unwrap_or_default().to_string()))],
                        (true, Some(_)) => return click(&chain, picked, ev),
                        _ if place => return click(&chain, picked, ev),
                        _ => {}
                    }
                }
                let typing = target.is_some_and(|e| e.is_text_field());
                let enter = ev.key == "Enter" || ev.key == " ";
                let pressable = target.is_some_and(|e| e.takes_enter());
                let on_a_key = ev.key == " " && target.is_some_and(|e| e.get("data-code").is_some());
                let allowed = match typing {
                    true => ev.key == "Enter" && target.is_some_and(|e| e.tag == "input"),
                    false => on_a_key || !(enter && pressable),
                };
                if ev.command || ev.repeat || !allowed {
                    return vec![];
                }

                let top = find(tree, &|e| e.get("data-layer").is_some()).unwrap_or(tree);
                let by_key = |e: &El<R<A>>| e.get("data-hotkey").is_some_and(|k| k.eq_ignore_ascii_case(&ev.key)) && !e.is_disabled();
                let by_code = |e: &El<R<A>>| e.get("data-code").is_some_and(|c| c.split(' ').any(|c| c == ev.code)) && !e.is_disabled();
                match find(top, &by_key).or_else(|| find(top, &by_code)) {
                    Some(Node::El(e)) => click(&[e], picked, ev),
                    _ => vec![],
                }
            }
            On::Drop => {
                let zone = chain.iter().rev().find(|e| e.get("data-zone").is_some());
                let mut out = vec![Root::Shell(ShellMsg::Unpick)];
                out.extend(zone.and_then(|e| e.handler(On::Drop)).and_then(|h| h.run(ev)));
                out
            }
            _ => chain.iter().rev().filter_map(|e| e.handler(kind)).find_map(|h| h.run(ev)).into_iter().collect(),
        }
    }
}

const WORDS: &str = "wordsFrom";

const LASTING: [&str; 2] = ["known", "speed"];
const ROUNDS_KEPT: usize = 20;

fn in_the_middle(saved: &Value) -> bool {
    matches!(saved["run"]["stage"].as_str(), Some("ask" | "told"))
}

fn round_of(words: &str, last: Value, store: &Store) -> Value {
    let before = store.rounds();
    let mut rounds: Vec<Value> =
        before.iter().filter(|r| r[WORDS].is_string() && r[WORDS] != last[WORDS] && r[WORDS] != words).cloned().collect();
    let found = before.iter().find(|r| r[WORDS] == words).cloned();
    if last[WORDS].is_string() && in_the_middle(&last) {
        rounds.push(last.clone());
    }
    let extra = rounds.len().saturating_sub(ROUNDS_KEPT);
    rounds.drain(..extra);
    let now = match found {
        Some(mut round) => {
            for name in LASTING {
                if let Some(v) = last.get(name) {
                    round[name] = v.clone();
                }
            }
            round
        }
        None => {
            let mut fresh = without_the_round(last);
            fresh[WORDS] = words.into();
            fresh
        }
    };
    store.set_rounds(&rounds);
    store.set_own(&now.to_string());
    now
}

fn without_the_round(mut saved: Value) -> Value {
    if let Value::Object(m) = &mut saved {
        m.remove("run");
    }
    saved
}

pub fn chain<'a, M>(tree: &'a Node<M>, path: &[usize]) -> Vec<&'a El<M>> {
    let mut out = Vec::new();
    let mut at = tree;
    out.extend(at.el());
    for i in path {
        let Some(next) = at.el().and_then(|e| e.kids.get(*i)) else { break };
        at = next;
        out.extend(at.el());
    }
    out
}

pub fn find<'a, M>(n: &'a Node<M>, fits: &dyn Fn(&El<M>) -> bool) -> Option<&'a Node<M>> {
    let e = n.el()?;
    if fits(e) {
        return Some(n);
    }
    e.kids.iter().find_map(|k| find(k, fits))
}

fn key<M: Clone>(chain: &[&El<Root<M>>], ev: &Event) -> Option<Root<M>> {
    let target = chain.last()?;
    let own = target.handler(On::Key).and_then(|h| h.run(ev));
    if own.is_some() {
        return own;
    }
    let stops_here = (target.is_text_field() && ev.key != "Escape") || ((ev.key == "Enter" || ev.key == " ") && target.takes_enter());
    if stops_here {
        return None;
    }
    chain.iter().rev().skip(1).filter_map(|e| e.handler(On::Key)).find_map(|h| h.run(ev))
}

fn click<M: Clone>(chain: &[&El<Root<M>>], picked: Option<&str>, ev: &Event) -> Vec<Root<M>> {
    if let Some(p) = picked {
        let mut on: Option<&str> = None;
        for e in chain.iter().rev() {
            if let Some(d) = e.get("data-drag") {
                if d == p {
                    return vec![Root::Shell(ShellMsg::Unpick)];
                }
                on = on.or(Some(d));
            }
            if e.get("data-zone").is_some() {
                let all = drags(e);
                let others = all.iter().filter(|x| **x != p).count();
                let index = on.and_then(|d| all.iter().position(|x| *x == d)).unwrap_or(others);
                let ev = Event { payload: p.to_string(), index, ..ev.clone() };
                let mut out = vec![Root::Shell(ShellMsg::Unpick)];
                out.extend(e.handler(On::Drop).and_then(|h| h.run(&ev)));
                return out;
            }
        }
    }
    let mut drag: Option<&str> = None;
    for (i, e) in chain.iter().enumerate().rev() {
        if e.is_disabled() {
            return vec![];
        }
        if let Some(h) = e.handler(On::Click) {
            return h.run(ev).into_iter().collect();
        }
        drag = drag.or(e.get("data-drag"));
        if let Some(w) = e.get("data-word") {
            let get = |n: &str| e.get(n).map(str::to_string);
            return vec![Root::Shell(ShellMsg::Card(WordTap {
                w: w.to_string(),
                id: get("id").unwrap_or_default(),
                en: get("data-en"),
                zy: get("data-zy"),
                py: get("data-py"),
                rect: ev.rect,
                room: ev.room,
            }))];
        }
        if i == 0 {
            break;
        }
    }
    match drag {
        Some(d) => vec![Root::Shell(ShellMsg::Pick(d.to_string()))],
        None => vec![],
    }
}

fn drags<M>(e: &El<M>) -> Vec<&str> {
    e.kids.iter().filter_map(Node::el).flat_map(|k| k.get("data-drag").into_iter().chain(drags(k)).collect::<Vec<_>>()).collect()
}

fn hold<M>(n: &mut Node<M>) {
    let Node::El(e) = n else { return };
    if e.get("data-start").is_some() && !e.is_disabled() {
        e.attrs.push(("disabled", "".into()));
        e.attrs.push(("aria-busy", "true".into()));
    }
    e.kids.iter_mut().for_each(hold);
}

fn mark_picked<M>(n: &mut Node<M>, picked: &str) {
    let Node::El(e) = n else { return };
    if let Some(d) = e.get("data-drag") {
        let on = d == picked;
        if on {
            e.class.push_str(" picked");
        }
        e.attrs.retain(|(k, _)| *k != "aria-pressed");
        e.attrs.push(("aria-pressed", if on { "true" } else { "false" }.into()));
    }
    if e.get("data-zone").is_some() {
        e.class.push_str(" can-drop");
        if !e.is_pressable() && e.get("tabindex").is_none() {
            e.attrs.push(("tabindex", "0".into()));
        }
    }
    for k in &mut e.kids {
        mark_picked(k, picked);
    }
}
