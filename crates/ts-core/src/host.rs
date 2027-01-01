use crate::app::*;
use crate::engine::{Engine, Out, Phase, Root, chain, find};
use crate::node::*;
use crate::rng::Rng;
use crate::shell::ShellMsg;
use crate::store::{Memory, Store};
use crate::types::*;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

type M<A> = Root<<A as Applet>::Msg>;
type Hear<E, N> = Rc<dyn Fn(E) -> Option<N>>;

type Asked<N> = (String, Option<String>, Hear<Result<String, Fault>, N>);

pub const START: f64 = 1_797_472_800_000.0;

enum Due<N> {
    Msg(u32, N),
    Sound(Sound, Hear<Sound, N>),
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Step {
    pub act: &'static str,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<Path>,

    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<f64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    pub state: &'static str,
    pub results: usize,
    pub completes: usize,
}

pub struct TestHost<A: Applet> {
    pub engine: Engine<A>,
    kv: Rc<Memory>,
    pub now: f64,
    config: Value,
    due: Vec<(f64, u64, Due<M<A>>)>,
    order: u64,
    mic: Option<Hear<Mic, M<A>>>,
    ear: Option<Hear<Heard, M<A>>>,
    eye: Option<Hear<Photo, M<A>>>,
    waiting: VecDeque<Asked<M<A>>>,
    focus: Option<String>,
    origin: Option<String>,
    ready: usize,
    results: Vec<AppletResult>,
    completes: Vec<Value>,
    errors: Vec<Fault>,

    pub played: Vec<Play>,
    pub not_preloaded: Vec<Clip>,
    lost: BTreeSet<String>,
    ahead: BTreeSet<String>,
    sounds_load: bool,
    pub played_back: usize,
    pub stopped_recording: usize,
    pub sound: Option<Recording>,
    pub sfx: Vec<Sfx>,
    pub fx: Vec<Fx>,
    pub downloads: Vec<(String, Rc<Vec<u8>>)>,
    pub printed: Vec<Rc<Vec<String>>>,
    pub can_print: bool,

    pub network: Vec<String>,
    broken_packs: BTreeMap<String, Option<String>>,

    pub steps: Vec<Step>,

    pub strict: bool,
}

pub type Path = Vec<usize>;

impl<A: Applet> Default for TestHost<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: Applet> TestHost<A> {
    pub fn new() -> Self {
        Self::with(json!({}))
    }

    pub fn with(config: Value) -> Self {
        Self::build(config, BTreeMap::new())
    }

    pub fn with_pack(name: &str, text: Option<&str>) -> Self {
        Self::build(json!({}), BTreeMap::from([(name.to_string(), text.map(str::to_string))]))
    }

    pub fn saved(&mut self) -> Value {
        self.engine.save();
        self.store().own().unwrap_or_default()
    }

    pub fn with_saved(own: &str) -> Self {
        let mut h = Self::new();
        h.store().set_own(own);
        h.engine = Engine::new(h.kv.clone(), 7);
        h.engine.offset_min = 480.0;
        h.boot();
        h
    }

    fn build(mut config: Value, broken_packs: BTreeMap<String, Option<String>>) -> Self {
        if config.get("seed").is_none() {
            config["seed"] = json!(7);
        }
        let kv = Rc::new(Memory::default());
        let mut h = TestHost {
            engine: Engine::new(kv.clone(), 7),
            kv,
            now: START,
            config,
            due: vec![],
            order: 0,
            mic: None,
            ear: None,
            eye: None,
            waiting: VecDeque::new(),
            focus: None,
            origin: None,
            ready: 0,
            results: vec![],
            completes: vec![],
            errors: vec![],
            played: vec![],
            not_preloaded: vec![],
            lost: BTreeSet::new(),
            ahead: BTreeSet::new(),
            sounds_load: true,
            played_back: 0,
            stopped_recording: 0,
            sound: None,
            sfx: vec![],
            fx: vec![],
            downloads: vec![],
            printed: vec![],
            can_print: true,
            network: vec![],
            broken_packs,
            steps: vec![],
            strict: true,
        };
        h.engine.offset_min = 480.0;
        h.boot();
        h
    }

    fn boot(&mut self) {
        let text = self.config.to_string();
        let (wanted, out) = self.engine.configure(&text);
        self.take(out);
        self.load(wanted);
    }

    fn load(&mut self, wanted: Vec<crate::engine::PackWanted>) {
        if !matches!(self.engine.phase, Phase::Loading) {
            return;
        }
        let mut packs: BTreeMap<String, Rc<str>> = BTreeMap::new();
        let mut bad = None;
        for w in wanted {
            let text = match (&w.given, self.broken_packs.get(&w.name)) {
                (Some(PackRef::Inline(v)), _) => Some(v.to_string()),
                (_, Some(t)) => t.clone(),
                (Some(PackRef::Url(u)), _) => {
                    self.network.push(u.clone());
                    None
                }
                (None, None) => read_pack(&format!("{}.json", w.name)),
            };
            match text {
                Some(t) => {
                    packs.insert(w.name, t.into());
                }
                None => bad = Some(Fault::pack(&w.name, "it is missing")),
            }
        }
        let out = self.engine.start(bad.map_or(Ok(packs), Err), self.now);
        self.take(out);
    }

    pub fn open(&mut self, mut config: Value) {
        config["seed"] = self.config["seed"].clone();
        self.config = config;
        self.reload();
    }

    pub fn reload(&mut self) {
        self.engine.save();
        let mut e = Engine::new(self.kv.clone(), 7);
        e.offset_min = self.engine.offset_min;
        e.reach.set_online(self.engine.reach.online());
        e.still = self.engine.still;
        self.engine = e;
        self.due.clear();
        self.mic = None;
        self.ear = None;
        self.eye = None;
        self.focus = None;
        self.origin = None;
        self.boot();
    }

    pub fn other_result(&mut self, applet: &'static str, s: Scored) {
        let r = AppletResult {
            applet: applet.into(),
            learner_id: self.engine.config().learner_id.clone(),
            item_id: s.item,
            at: crate::time::iso(self.now),
            correct: s.correct,
            error_type: s.error,
            hints_used: s.hints,
            confidence: s.confidence,
            duration_ms: s.ms,
            detail: if s.detail.is_empty() { None } else { Some(s.detail) },
        };
        Store::new(self.kv.clone(), &self.engine.config().learner_id.clone(), applet).append(&r);
        self.steps.push(Step { act: "other", name: applet.into(), result: serde_json::to_value(&r).ok(), ..Step::default() });
        let out = self.engine.store_changed(self.now);
        self.take(out);
        self.did();
    }

    fn take(&mut self, out: Vec<Out<M<A>>>) {
        for o in out {
            match o {
                Out::Ready => self.ready += 1,
                Out::Error(f) => self.errors.push(f),
                Out::Restart => {
                    self.due.clear();
                    let wanted = self.engine.load();
                    self.load(wanted);
                }
                Out::Effect(e) => self.effect(e),
            }
        }
    }

    fn at(&mut self, ms: f64, what: Due<M<A>>) {
        self.order += 1;
        self.due.push((self.now + ms, self.order, what));
    }

    fn effect(&mut self, e: Effect<M<A>>) {
        match e {
            Effect::Result(r) => self.results.push(r),
            Effect::Complete(v) => self.completes.push(v),
            Effect::Report(f) | Effect::Fail(f) => self.errors.push(f),
            Effect::Focus(id) if id.is_empty() => {
                let to = self.origin.take();
                self.go_to(to);
            }
            Effect::Focus(id) => {
                if id == "ts-card" || id == "ts-panel" {
                    self.origin = self.focus.clone();
                }
                self.go_to(Some(id));
            }
            Effect::After { id, ms, msg } => self.at(ms, Due::Msg(id, msg)),
            Effect::Cancel(id) => self.due.retain(|(_, _, d)| !matches!(d, Due::Msg(i, _) if *i == id)),
            Effect::Play { what, on } => {
                self.hush();
                let mut t = f64::from(what.wait);
                self.at(t, Due::Sound(Sound::Started, on.clone()));
                for (i, c) in what.clips.iter().enumerate() {
                    self.at(t, Due::Sound(Sound::At(i), on.clone()));
                    t += clip_ms(c, what.rate) + f64::from(what.gap);
                }
                self.at(t, Due::Sound(Sound::Ended, on));
                self.not_preloaded.extend(what.clips.iter().filter(|c| !self.engine.reach.has(&c.url)).cloned());
                self.played.push(what);
            }
            Effect::PlayBack { what, on } => {
                self.hush();
                self.at(0.0, Due::Sound(Sound::Started, on.clone()));
                self.at(f64::from(what.seconds()) * 1000.0, Due::Sound(Sound::Ended, on));
                self.played_back += 1;
            }
            Effect::SoundOf { on, .. } => self.hear(&on, self.sound.clone()),
            Effect::Hush => self.hush(),
            Effect::Preload(clips) => {
                self.ahead.extend(clips.into_iter().map(|c| c.url));
                self.load_ahead();
            }
            Effect::Letters(_) => {}
            Effect::OpenMic { .. } => {}
            Effect::Record { on, .. } => {
                self.mic = Some(on.clone());
                self.hear(&on, Mic::Recording);
            }
            Effect::StopRecord => self.stopped_recording += 1,
            Effect::Listen { on } => {
                self.ear = Some(on.clone());
                self.hear(&on, Heard::Listening);
            }
            Effect::StopListen => {}
            Effect::Camera { on } => {
                self.eye = Some(on.clone());
                self.hear(&on, Photo::Open);
            }
            Effect::Snap { on, .. } | Effect::PickPhoto { on, .. } => self.eye = Some(on),
            Effect::StopCamera => {}
            Effect::Fetch { url, body, on } => match url.strip_prefix("pack:") {
                Some(p) => {
                    let given = self.config["packs"].get(p.trim_end_matches(".json")).map(Value::to_string);
                    let r = if self.engine.reach.online() {
                        given.or_else(|| read_pack(p)).ok_or_else(|| Fault::pack(p, "it is missing"))
                    } else {
                        Err(Fault::pack(p, "there is no connection"))
                    };
                    self.hear(&on, r);
                }
                None => {
                    self.network.push(url.clone());
                    self.waiting.push_back((url, body, on));
                }
            },
            Effect::FetchFile { path, on } => {
                let m = match pack_bytes(&path) {
                    Some(b) if self.engine.reach.online() => Loaded::Done(b),
                    Some(_) => Loaded::Failed(Fault::new(ErrorCode::NetworkNeeded, "there is no connection")),
                    None => Loaded::Failed(Fault::pack(&path, "it is missing")),
                };
                self.hear(&on, m);
            }
            Effect::Sfx(s) => self.sfx.push(s),
            Effect::Fx(f) => {
                if self.by_id(f.at()).is_none() {
                    self.lost.insert(f.at().to_string());
                }
                self.fx.push(f);
            }
            Effect::Buzz(_) | Effect::Tell | Effect::WordsFrom(_) | Effect::Announce(_) => {}
            Effect::Print { pages, on, .. } => {
                if self.can_print {
                    self.printed.push(pages);
                }
                self.hear(&on, self.can_print);
            }
            Effect::Download { name, bytes, .. } => self.downloads.push((name, bytes)),
        }
    }

    fn hush(&mut self) {
        self.due.retain(|(_, _, d)| !matches!(d, Due::Sound(..)));
    }

    fn hear<E>(&mut self, on: &Hear<E, M<A>>, e: E) {
        if let Some(m) = on(e) {
            self.send(m);
        }
    }

    fn send(&mut self, m: M<A>) {
        let out = self.engine.send(m, self.now);
        self.take(out);
    }

    pub fn msg(&mut self, m: A::Msg) {
        self.send(Root::App(m));
    }

    pub fn wait(&mut self, ms: f64) {
        self.run(ms);
        match self.steps.last_mut() {
            Some(s) if s.act == "wait" => s.ms = Some(s.ms.unwrap_or(0.0) + ms),
            _ => self.steps.push(Step { act: "wait", ms: Some(ms), ..Step::default() }),
        }
        self.did();
    }

    fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        loop {
            let next = self.due.iter().map(|(t, n, _)| (*t, *n)).min_by(|a, b| a.partial_cmp(b).unwrap());
            let frame = self.engine.animating().then_some(self.now + 1000.0 / 60.0);
            match (next, frame) {
                (Some((t, n)), f) if t <= end && f.is_none_or(|f| t <= f) => {
                    self.now = self.now.max(t);
                    let i = self.due.iter().position(|(_, m, _)| *m == n).unwrap();
                    match self.due.remove(i).2 {
                        Due::Msg(_, m) => self.send(m),
                        Due::Sound(s, on) => self.hear(&on, s),
                    }
                }
                (_, Some(f)) if f <= end => {
                    self.now = f;
                    let out = self.engine.tick(f);
                    self.take(out);
                }
                _ => break,
            }
        }
        self.now = end;
    }

    pub fn settle(&mut self, max_ms: f64) {
        let end = self.now + max_ms;
        while self.now < end && (!self.due.is_empty() || self.engine.animating()) {
            self.wait(50.0);
        }
    }

    pub fn days_later(&mut self, days: f64) {
        self.engine.save();
        self.now += days * 86_400_000.0;
        self.reload();
    }

    pub fn view(&self) -> Node<M<A>> {
        self.engine.view(self.now)
    }
    pub fn state(&self) -> &'static str {
        self.engine.state()
    }
    pub fn app(&self) -> &A {
        self.engine.app().expect("the applet is not running")
    }
    pub fn env(&self) -> Rc<Env> {
        self.engine.env().expect("the applet is not running").clone()
    }
    pub fn store(&self) -> Store {
        self.engine.store().expect("no store yet").clone()
    }
    pub fn results(&self) -> &[AppletResult] {
        &self.results
    }
    pub fn last(&self) -> &AppletResult {
        self.results.last().expect("no applet:result was sent")
    }
    pub fn completes(&self) -> &[Value] {
        &self.completes
    }
    pub fn errors(&self) -> &[Fault] {
        &self.errors
    }
    pub fn ready(&self) -> usize {
        self.ready
    }

    pub fn said(&self) -> String {
        self.engine.shell.said().to_string()
    }

    pub fn card(&self) -> Option<String> {
        self.engine.shell.card_word().map(str::to_string)
    }

    pub fn text(&self) -> String {
        let t = self.view();
        let stage = find(&t, &|e| e.get("id") == Some("ts-stage")).expect("no stage");
        text_of(stage)
    }

    pub fn all_text(&self) -> String {
        text_of(&self.view())
    }
    pub fn shows(&self, s: &str) -> bool {
        self.text().contains(s)
    }
    pub fn has_id(&self, id: &str) -> bool {
        self.by_id(id).is_some()
    }

    pub fn text_in(&self, id: &str) -> String {
        let t = self.view();
        find(&t, &|e| e.get("id") == Some(id)).map(text_of).unwrap_or_else(|| panic!("no element with id {id:?}"))
    }

    pub fn attr(&self, id: &str, name: &str) -> Option<String> {
        let t = self.view();
        let e = find(&t, &|e| e.get("id") == Some(id)).and_then(Node::el).unwrap_or_else(|| panic!("no element with id {id:?}"));
        if name == "class" { Some(e.class.clone()) } else { e.get(name).map(str::to_string) }
    }

    pub fn controls(&self) -> Vec<String> {
        let t = self.view();
        all(&t).iter().filter(|(_, e)| is_control(e) && !e.is_disabled()).map(|(_, e)| name_of(e)).collect()
    }

    pub fn canvas(&self, id: &str) -> crate::draw::Canvas {
        let t = self.view();
        find(&t, &|e| e.get("id") == Some(id))
            .and_then(Node::el)
            .and_then(|e| e.canvas.clone())
            .unwrap_or_else(|| panic!("no canvas with id {id:?}"))
    }

    fn by_id(&self, id: &str) -> Option<Path> {
        let t = self.view();
        all(&t).into_iter().find(|(_, e)| e.get("id") == Some(id)).map(|(p, _)| p)
    }

    fn control(&self, name: &str) -> Path {
        let t = self.view();
        let list: Vec<(Path, String, bool)> =
            all(&t).into_iter().filter(|(_, e)| is_control(e)).map(|(p, e)| (p, name_of(e), e.is_disabled())).collect();
        let exact: Vec<_> = list.iter().filter(|c| c.1 == name).collect();
        let part: Vec<_> = list.iter().filter(|c| c.1.contains(name)).collect();
        let hit = if exact.is_empty() { part } else { exact };
        let names = || list.iter().map(|c| format!("{:?}{}", c.1, if c.2 { " (disabled)" } else { "" })).collect::<Vec<_>>().join(", ");
        match hit.as_slice() {
            [] => panic!("no control named {name:?}. State {}. Controls: {}", self.state(), names()),
            [one] => {
                assert!(!one.2, "{name:?} is disabled in state {}", self.state());
                one.0.clone()
            }
            many => {
                let on: Vec<_> = many.iter().filter(|c| !c.2).collect();
                assert!(!on.is_empty(), "every control named {name:?} is disabled");
                assert!(on.len() == 1, "{} controls are named {name:?}; use click_id. Controls: {}", on.len(), names());
                on[0].0.clone()
            }
        }
    }

    #[track_caller]
    fn did(&mut self) {
        let (state, results, completes) = (self.state(), self.results.len(), self.completes.len());
        if let Some(s) = self.steps.last_mut() {
            (s.state, s.results, s.completes) = (state, results, completes);
        }
        if self.strict {
            let bad = self.audit();
            let what = self.steps.last().map(|s| format!("{} {:?}", s.act, s.name)).unwrap_or_default();
            assert!(bad.is_empty(), "after {what}, in state {state:?}:\n- {}", bad.join("\n- "));
        }
    }
    fn name_at(&self, p: &[usize]) -> String {
        let t = self.view();
        chain(&t, p).last().map(|e| name_of(e)).unwrap_or_default()
    }

    #[track_caller]
    pub fn keep(&self, name: &str) {
        self.plays_offline();
        let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("run with cargo test"));
        let steps: Vec<String> =
            self.steps.iter().map(|s| format!("  {}", serde_json::to_string(s).expect("a step is plain data"))).collect();
        let text =
            format!("{{\n \"applet\": {:?},\n \"config\": {},\n \"steps\": [\n{}\n ]\n}}\n", A::META.slug, self.config, steps.join(",\n"));
        let file = dir.join(format!("{name}.json"));
        if std::fs::read_to_string(&file).ok().as_deref() != Some(&text) {
            std::fs::write(&file, text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        }
    }

    fn fire(&mut self, path: &[usize], kind: On, ev: Event) {
        let tree = self.view();
        for m in self.engine.route(&tree, path, kind, &ev) {
            self.send(m);
        }
        self.engine.save();
        self.keep_focus();
    }

    fn keep_focus(&mut self) {
        let Some(id) = self.focus.clone() else { return };
        let t = self.view();
        let list = all(&t);
        if list.iter().any(|(_, e)| e.get("id") == Some(&id) && !e.is_disabled()) {
            return;
        }
        let asks = |p: &Path| chain(&t, p).iter().any(|e| e.get("data-layer").is_some());
        let mut next = list.iter().filter(|(_, e)| e.get("data-focus").is_some());
        let first = next.clone().find(|(p, _)| asks(p)).or_else(|| next.next());
        let id = first.and_then(|(_, e)| e.get("id")).unwrap_or("ts-stage").to_string();
        self.go_to(Some(id));
    }

    pub fn click(&mut self, name: &str) {
        let p = self.control(name);
        self.press_at(&p);
    }

    pub fn click_id(&mut self, id: &str) {
        let p = self.by_id(id).unwrap_or_else(|| panic!("no element with id {id:?}. State {}", self.state()));
        self.press_at(&p);
    }
    #[track_caller]
    fn press_at(&mut self, p: &[usize]) {
        self.steps.push(Step { act: "click", path: Some(p.to_vec()), name: self.name_at(p), ..Step::default() });
        self.press(p);
        self.did();
    }
    fn press(&mut self, p: &[usize]) {
        let room = (self.engine.width, 900.0);
        let rect = Rect { x: 40.0, y: 120.0, w: 60.0, h: 40.0 };
        let tree = self.view();
        if let Some(id) = chain(&tree, p).last().and_then(|e| e.get("id")) {
            self.go_to(Some(id.to_string()));
        }
        self.fire(p, On::Click, Event { rect, room, ..Event::default() });
    }

    pub fn tap_word(&mut self, w: &str) {
        let t = self.view();
        let p = all(&t).into_iter().find(|(_, e)| e.get("data-word") == Some(w)).map(|(p, _)| p);
        let p = p.unwrap_or_else(|| panic!("the word {w:?} cannot be tapped. State {}", self.state()));
        self.press_at(&p);
    }

    pub fn type_into(&mut self, label: &str, value: &str) {
        let p = self.control(label);
        let t = self.view();
        self.go_to(chain(&t, &p).last().and_then(|e| e.get("id")).map(str::to_string));
        self.steps.push(Step { act: "type", path: Some(p.clone()), name: label.into(), text: Some(value.into()), ..Step::default() });
        self.fire(&p, On::Input, Event { value: value.into(), ..Event::default() });
        self.did();
    }

    pub fn set(&mut self, label: &str, value: &str) {
        let p = self.control(label);
        let checked = value == "true";
        self.steps.push(Step { act: "set", path: Some(p.clone()), name: label.into(), text: Some(value.into()), ..Step::default() });
        for on in [On::Input, On::Change] {
            self.fire(&p, on, Event { value: value.into(), checked, ..Event::default() });
        }
        self.did();
    }

    pub fn key(&mut self, key: &str) {
        self.key_code(key, "");
    }

    pub fn key_code(&mut self, key: &str, code: &str) {
        let p = self.focus.clone().and_then(|id| self.by_id(&id)).or_else(|| self.by_id("ts-stage")).unwrap_or_default();
        let tree = self.view();
        let target = chain(&tree, &p);
        let pressable = target.last().is_some_and(|e| e.takes_enter());
        let tile = target.last().is_some_and(|e| e.get("data-drag").is_some() || e.get("data-code").is_some());
        let ev = Event { key: key.into(), code: code.into(), ..Event::default() };
        self.steps.push(Step { act: "key", path: Some(p.clone()), key: key.into(), code: code.into(), ..Step::default() });
        self.fire(&p, On::Key, ev);
        if pressable && (key == "Enter" || key == " " && !tile) {
            self.press(&p);
        }
        self.did();
    }

    pub fn focus(&mut self, id: &str) {
        assert!(self.has_id(id), "no element with id {id:?}");
        self.go_to(Some(id.into()));
    }

    fn go_to(&mut self, id: Option<String>) {
        if self.focus == id {
            return;
        }
        let old = std::mem::replace(&mut self.focus, id.clone());
        for (id, kind) in [(old, On::Blur), (id, On::Focus)] {
            if let Some(p) = id.and_then(|id| self.by_id(&id)) {
                self.fire(&p, kind, Event::default());
            }
        }
    }
    pub fn focused(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    pub fn drag(&mut self, payload: &str, zone: &str, index: usize) {
        let t = self.view();
        let from = all(&t).into_iter().find(|(_, e)| e.get("data-drag") == Some(payload)).map(|(p, _)| p);
        let from = from.unwrap_or_else(|| panic!("nothing to drag with payload {payload:?}. Draggable: {:?}", self.drags()));
        let p = all(&t).into_iter().find(|(_, e)| e.get("data-zone") == Some(zone)).map(|(p, _)| p);
        let p = p.unwrap_or_else(|| panic!("no zone {zone:?}"));
        self.steps.push(Step {
            act: "drag",
            name: self.name_at(&from),
            path: Some(from),
            to: Some(p.clone()),
            index: Some(index),
            ..Step::default()
        });
        self.go_to(Some("ts-stage".into()));
        self.fire(&p, On::Drop, Event { payload: payload.into(), index, ..Event::default() });
        self.did();
    }

    pub fn carry(&mut self, payload: &str, zone: &str, index: usize) {
        let id_of = |h: &Self, path: &Path| {
            let t = h.view();
            chain(&t, path).last().and_then(|e| e.get("id")).map(str::to_string).expect("tiles and zones need an id")
        };
        let find = |h: &Self, name: &str, v: &str| {
            let t = h.view();
            all(&t).into_iter().find(|(_, e)| e.get(name) == Some(v)).map(|(p, _)| p).unwrap_or_else(|| panic!("no {name} {v:?}"))
        };
        let tile = find(self, "data-drag", payload);
        let id = id_of(self, &tile);
        self.go_to(Some(id));
        self.key(" ");
        let place = find(self, "data-zone", zone);
        let t = self.view();
        let inside: Vec<Path> = all(&t)
            .into_iter()
            .filter(|(p, e)| p.starts_with(&place) && *p != place && e.get("data-drag").is_some())
            .map(|(p, _)| p)
            .collect();
        let to = inside.get(index).cloned().unwrap_or(place);
        let id = id_of(self, &to);
        self.go_to(Some(id));
        self.key("Enter");
    }

    pub fn drags(&self) -> Vec<String> {
        let t = self.view();
        all(&t).iter().filter_map(|(_, e)| e.get("data-drag").map(str::to_string)).collect()
    }
    pub fn zones(&self) -> Vec<String> {
        let t = self.view();
        all(&t).iter().filter_map(|(_, e)| e.get("data-zone").map(str::to_string)).collect()
    }

    pub fn draw(&mut self, id: &str, pts: &[[f32; 2]]) {
        self.draw_with(id, pts, PointerKind::Mouse, 0.5);
    }
    pub fn draw_with(&mut self, id: &str, pts: &[[f32; 2]], kind: PointerKind, pressure: f32) {
        assert!(!pts.is_empty());
        let path = self.by_id(id);
        let size = self.canvas_size(id);
        let pts: Vec<[f32; 2]> = pts.iter().map(|p| p.map(|x| (x * 10.0).round() / 10.0)).collect();
        self.steps.push(Step { act: "draw", path, name: id.into(), points: pts.clone(), size, ..Step::default() });
        for (i, p) in pts.iter().enumerate() {
            let on = if i == 0 { On::Down } else { On::Move };
            self.pointer(id, on, *p, kind, pressure);
            self.now += 8.0;
        }
        self.pointer(id, On::Up, pts[pts.len() - 1], kind, pressure);
        self.did();
    }

    fn canvas_size(&self, id: &str) -> Option<[f32; 2]> {
        let t = self.view();
        let n = find(&t, &|e| e.get("id") == Some(id))?;
        let drawn = find(n, &|e| e.canvas.is_some()).and_then(Node::el).and_then(|e| e.canvas.as_ref()).map(|c| [c.w, c.h]);
        drawn.or_else(|| {
            let of: Vec<f32> = n.el()?.get("viewBox")?.split(' ').filter_map(|x| x.parse().ok()).collect();
            Some([*of.get(2)?, *of.get(3)?])
        })
    }
    fn device(&mut self, what: &str) {
        self.steps.push(Step { act: "device", text: Some(what.into()), ..Step::default() });
    }
    pub fn pointer(&mut self, id: &str, on: On, p: [f32; 2], kind: PointerKind, pressure: f32) {
        let path = self.by_id(id).unwrap_or_else(|| panic!("no element with id {id:?}. State {}", self.state()));
        let at = vec![Sample { x: p[0], y: p[1], t: self.now, pressure }];
        self.fire(&path, on, Event { pointer: 1, kind, at, ..Event::default() });
        if on == On::Down && self.attr(id, "tabindex").is_some() {
            self.go_to(Some(id.into()));
        }
    }

    pub fn recorded(&mut self, samples: Vec<f32>, rate: f32) {
        let on = self.mic.take().expect("the applet is not recording");
        self.device("recorded");
        self.hear(&on, Mic::Done(Recording { rate, samples: Rc::new(samples) }));
        self.did();
    }
    pub fn mic(&mut self, m: Mic) {
        let on = self.mic.clone().expect("the applet did not ask for the microphone");
        self.device("microphone");
        self.hear(&on, m);
        self.did();
    }
    pub fn is_recording(&self) -> bool {
        self.mic.is_some()
    }
    pub fn heard(&mut self, e: Heard) {
        let on = self.ear.clone().expect("the applet is not listening");
        self.device("heard");
        self.hear(&on, e);
        self.did();
    }
    pub fn photo(&mut self, e: Photo) {
        let on = self.eye.clone().expect("the applet did not ask for a photo");
        self.device("photo");
        self.hear(&on, e);
        self.did();
    }

    pub fn answer(&mut self, r: Result<&str, Fault>) -> Option<String> {
        let (_, body, on) = self.waiting.pop_front().expect("the applet did not ask the network");
        self.hear(&on, r.map(str::to_string));
        body
    }
    pub fn online(&mut self, yes: bool) {
        self.engine.reach.set_online(yes);
        self.load_ahead();
    }
    pub fn sounds_load(&mut self, yes: bool) {
        self.sounds_load = yes;
        self.load_ahead();
    }
    fn load_ahead(&mut self) {
        for url in &self.ahead {
            self.engine.reach.ask(url);
        }
        if self.sounds_load && self.engine.reach.online() {
            for url in std::mem::take(&mut self.ahead) {
                self.engine.reach.add(&url);
                self.engine.reach.settle(&url);
            }
        }
    }

    #[track_caller]
    fn plays_offline(&self) {
        assert!(
            self.not_preloaded.is_empty(),
            "played without loading it ahead, so it fails offline: {:?}. Give the clips of the next round to cx.preload while the first and the last screen show",
            self.not_preloaded
        );
    }

    pub fn export(&self) -> String {
        self.store().export(self.now)
    }
    pub fn import(&mut self, text: &str) {
        self.send(Root::Shell(ShellMsg::Import(text.into())));
    }

    pub fn audit(&self) -> Vec<String> {
        let t = self.view();
        let mut bad: Vec<String> =
            self.lost.iter().map(|id| format!("a stamp or another effect goes to the id {id:?}, which is not on the screen")).collect();
        let list = all(&t);
        let mut ids = BTreeMap::new();
        for (_, e) in &list {
            if let Some(id) = e.get("id") {
                *ids.entry(id.to_string()).or_insert(0) += 1;
            }
            if is_control(e) && name_of(e).trim().is_empty() {
                bad.push(format!("a <{}> has no name: class {:?}, id {:?}", e.tag, e.class, e.get("id")));
            }
            if let (true, Some(a)) = (is_control(e) && e.tag != "select", e.get("aria-label")) {
                let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
                let seen = plain(&e.kids.iter().map(text_of).collect::<String>());
                if !plain(a).contains(&seen) {
                    bad.push(format!("the control named {a:?} shows the text {seen:?}, which is not in its name"));
                }
            }
            if (e.canvas.is_some() || e.tag == "video") && e.get("aria-label").is_none() && e.get("aria-hidden").is_none() {
                bad.push(format!("a <{}> has no description", e.tag));
            }
            let painted = ["fill", "stroke", "color", "stop-color"].iter().filter_map(|n| e.get(n)).chain([e.style.as_str()]);
            for c in painted.filter_map(fixed_colour) {
                bad.push(format!("the fixed colour {c:?} on a <{}>: class {:?}. Use a colour of the shared style sheet", e.tag, e.class));
            }
            if e.canvas.as_ref().is_some_and(|c| c.ops.iter().any(|o| format!("{o:?}").contains("Rgb("))) {
                bad.push("a fixed colour on a canvas. Use a named Ink".into());
            }
            if e.tag == "svg" && e.get("aria-label").is_none() && e.get("aria-hidden").is_none() {
                bad.push(format!("an <svg> is neither named nor hidden: class {:?}", e.class));
            }
            if is_control(e)
                && e.on.is_empty()
                && !matches!(e.tag, "a" | "summary")
                && e.get("data-drag").is_none()
                && e.get("data-word").is_none()
                && !e.is_disabled()
            {
                let zone = list
                    .iter()
                    .any(|(p, z)| z.get("data-zone").is_some() && list.iter().any(|(q, x)| std::ptr::eq(*x, *e) && q.starts_with(p)));
                if !zone {
                    bad.push(format!("the control {:?} does nothing", name_of(e)));
                }
            }
            if is_control(e) && e.kids.iter().any(holds_control) {
                bad.push(format!("the control {:?} has another control inside it", name_of(e)));
            }
        }
        bad.extend(ids.into_iter().filter(|(_, n)| *n > 1).map(|(id, n)| format!("the id {id:?} is used {n} times")));
        let all_text = text_of(&t);
        let s = ts_lang::script::simplified_only(&all_text);
        if !s.is_empty() {
            bad.push(format!("Simplified characters on the screen: {s:?}"));
        }
        for x in unmarked(&t, false) {
            bad.push(format!("Chinese text without lang=\"zh-Hant-TW\": {x:?}"));
        }
        if !matches!(self.engine.phase, Phase::Fail(_)) && !A::META.states.contains(&self.state()) {
            bad.push(format!("the state {:?} is not in META.states", self.state()));
        }
        bad
    }

    #[track_caller]
    pub fn check_screen(&self) {
        let bad = self.audit();
        assert!(bad.is_empty(), "in state {:?}:\n- {}", self.state(), bad.join("\n- "));
    }
}

#[track_caller]
pub fn shared_checks<A: Applet>(play: impl Fn(&mut TestHost<A>)) {
    shared_checks_with(json!({}), play);
}

fn pack_value(name: &str) -> Value {
    let text = read_pack(&format!("{name}.json")).unwrap_or_else(|| panic!("packs/{name}.json"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("packs/{name}.json: {e}"))
}

pub fn recorded(n: usize) -> Value {
    let mut list = pack_value("vocab");
    let items = list["items"].as_array_mut().expect("the list has items");
    items.retain(|w| w["audio"].as_array().is_some_and(|a| !a.is_empty()));
    items.truncate(n);
    json!({ "vocab": list })
}

pub fn unrecorded() -> Value {
    fn mute(v: &mut Value) {
        match v {
            Value::Object(o) => {
                o.remove("audio");
                o.values_mut().for_each(mute);
            }
            Value::Array(a) => a.iter_mut().for_each(mute),
            _ => {}
        }
    }
    let quiet = |name: &str| {
        let mut v = pack_value(name);
        mute(&mut v);
        v
    };
    json!({ "vocab": quiet("vocab"), "packs": { "sentences": quiet("sentences"), "grammar": quiet("grammar"), "sounds": quiet("sounds") } })
}

pub fn list_of(n: usize, change: impl Fn(&mut Value)) -> Value {
    let mut list = pack_value("vocab");
    let items = list["items"].as_array_mut().expect("the list has items");
    items.truncate(n);
    items.iter_mut().for_each(change);
    json!({ "vocab": list })
}

pub fn wordy() -> Value {
    const MORE: &str =
        "with a long note, as a teacher may write it for a class that needs to know when the word is used and when another one is better";
    list_of(usize::MAX, |w| w["gloss"] = json!(format!("{} ({MORE})", w["gloss"].as_str().unwrap_or_default())))
}

pub fn shared_checks_with<A: Applet>(config: Value, play: impl Fn(&mut TestHost<A>)) {
    let m = A::META;
    assert!((1..=114).contains(&m.no));
    assert!(!m.slug.is_empty() && m.slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "slug {:?}", m.slug);
    assert!(m.states.contains(&"error") && m.states.contains(&"idle"), "META.states needs idle and error");

    let cat: Value = serde_json::from_str(&std::fs::read_to_string(root().join("catalog/applets.json")).expect("catalog/applets.json"))
        .expect("the catalog is JSON");
    let row = cat["applets"]
        .as_array()
        .and_then(|a| a.iter().find(|r| r["no"] == m.no))
        .unwrap_or_else(|| panic!("applet {} is not in the catalog", m.no));
    assert_eq!(row["slug"], m.slug, "slug in the catalog");
    assert_eq!(row["title"], m.title, "title in the catalog");
    let fixed: Vec<&str> = declared(A::CSS).into_iter().filter_map(fixed_colour).collect();
    assert!(fixed.is_empty(), "fixed colours in CSS: {fixed:?}. Use the colours of the shared style sheet, such as var(--accent)");

    let h = TestHost::<A>::new();
    assert_eq!(h.errors(), &[], "no applet:error at the start");
    assert_eq!(h.ready(), 1, "applet:ready is sent once");
    h.check_screen();
    assert!(h.network.is_empty(), "requests outside the data packs: {:?}", h.network);

    for p in m.packs.iter().chain(&["lexicon"]) {
        for broken in [None, Some("{"), Some("[]")] {
            let h = TestHost::<A>::with_pack(p, broken);
            if *p == "lexicon" && broken == Some("[]") {
                continue;
            }
            assert_eq!(h.state(), "error", "pack {p} as {broken:?}");
            assert_eq!(h.errors().len(), 1, "one applet:error for pack {p}");
            assert_eq!(h.errors()[0].code, ErrorCode::MissingPack);
            assert!(h.text().contains("Try again"));
            h.check_screen();
        }
    }
    let h = TestHost::<A>::with(json!({"locale": "xx"}));
    assert_eq!(h.errors()[0].code, ErrorCode::BadConfig);
    for old in ["null", "[]", "3", "{\"other\":true}", "{\"run\":7,\"items\":{}}", "{"] {
        let h = TestHost::<A>::with_saved(old);
        assert!(
            h.errors().is_empty() && h.state() != "error",
            "the saved state {old} of another version stops the applet: {:?}",
            h.errors()
        );
        h.check_screen();
    }

    let mut walks: Vec<(&str, Value, u64)> = [1, 2, 3].map(|seed| ("the built-in list", json!({}), seed)).into();
    walks.extend([("a list of one word", list_of(1, |_| {}), 4), ("a list of five words", list_of(5, |_| {}), 5)]);
    walks.extend([("no recordings", unrecorded(), 6), ("long meanings", wordy(), 7), ("no connection", json!({}), 8)]);
    if config != json!({}) {
        walks.push(("the list of this test", config.clone(), 9));
    }
    for (name, config, seed) in walks {
        walk::<A>(name, config, seed);
    }

    let mut h = TestHost::<A>::with(config.clone());
    play(&mut h);
    assert!(h.errors().is_empty(), "applet:error during play: {:?}", h.errors());
    if m.states.contains(&"done") {
        assert!(!h.completes().is_empty(), "applet:complete was not sent. State {:?}", h.state());
    }
    assert!(h.steps.len() >= 3, "play() should play the applet");
    h.keep("play");
    h.engine.save();
    let own = h.store().own();
    let file = h.export();
    h.reload();
    h.engine.save();
    assert_eq!(h.store().own(), own, "a reload keeps the state");
    let mut other = TestHost::<A>::with(config);
    other.import(&file);
    other.engine.save();
    assert_eq!(other.store().own(), own, "an exported file brings the state back");
}

struct Trail {
    of: String,
    steps: Vec<String>,
}

impl Drop for Trail {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let last = &self.steps[self.steps.len().saturating_sub(25)..];
            eprintln!("The random walk with {} stopped after {} steps. The last ones:\n  {}", self.of, self.steps.len(), last.join("\n  "));
        }
    }
}

const WALK: usize = 70;

pub fn walk<A: Applet>(with: &str, mut config: Value, seed: u64) {
    config["seed"] = json!(seed);
    let mut trail = Trail { of: format!("{with}, seed {seed}"), steps: vec!["open".into()] };
    let mut h = TestHost::<A>::with(config);
    h.online(with != "no connection");
    h.check_screen();
    let mut rng = Rng::new(seed);
    let (mut pressed, mut refused) = (false, false);
    for _ in 0..WALK {
        let (before, sent) = (h.state(), h.completes.len());
        let step = h.any_step(&mut rng);
        let named = if let Try::Press(p, _) | Try::Type(p, _) | Try::Set(p, _) = &step { h.name_at(p) } else { String::new() };
        trail.steps.push(format!("{step:?} {named}"));
        pressed = match step {
            Try::Reload => false,
            Try::Press(_, true) => true,
            _ => pressed,
        };
        refused |= matches!(step, Try::Device(_));
        let reloaded = matches!(step, Try::Reload);
        h.attempt(step);
        if let Some(t) = trail.steps.last_mut() {
            t.push_str(&format!(" -> {}", h.state()));
        }
        assert!(!matches!(h.engine.phase, Phase::Fail(_)), "the applet stopped: {:?}", h.errors());
        assert!(refused || h.errors().is_empty(), "applet:error without a reason: {:?}", h.errors());
        h.plays_offline();
        assert!(!pressed || h.goes_on(), "nothing on the screen can be pressed, and nothing is coming. State {:?}", h.state());
        if A::META.states.contains(&"done") && !reloaded {
            let (now, more) = (h.state() == "done" && before != "done", h.completes.len() - sent);
            assert!(more == usize::from(now), "{more} applet:complete events, state {before:?} to {:?}", h.state());
        }
    }
}

#[derive(Debug)]
enum Try {
    Press(Path, bool),
    Type(Path, String),
    Set(Path, String),
    Key(&'static str, Option<String>),
    Drag(String, String, usize),
    Draw(String, Vec<[f32; 2]>, PointerKind),
    Wait(f64),
    Device(usize),
    Online(bool),
    Other(String, bool),
    Reload,
}

impl<A: Applet> TestHost<A> {
    fn any_step(&self, rng: &mut Rng) -> Try {
        let t = self.view();
        let list = all(&t);
        let layer = list.iter().rfind(|(_, e)| e.get("data-layer").is_some()).map(|(p, _)| p.clone()).unwrap_or_default();
        let stage = list.iter().find(|(_, e)| e.get("id") == Some("ts-stage")).map(|(p, _)| p.clone()).unwrap_or_default();
        let here: Vec<&(Path, &El<M<A>>)> = list.iter().filter(|(p, e)| p.starts_with(&layer) && !is_off(e)).collect();
        let inside = |p: &Path| layer.is_empty() && p.starts_with(&stage);
        let press = |yes: bool| -> Vec<Try> {
            let can = |p: &Path, e: &El<M<A>>| {
                let takes = e.handler(On::Click).is_some() || e.get("data-word").is_some();
                takes && inside(p) == yes && e.get("type") != Some("file")
            };
            here.iter().filter(|(p, e)| can(p, e)).map(|(p, _)| Try::Press(p.clone(), yes)).collect()
        };
        let mut from: Vec<Try> = vec![];
        let waiting = self.mic.is_some() || self.ear.is_some() || self.eye.is_some() || !self.waiting.is_empty();
        match rng.below(100) {
            0..30 if waiting => return Try::Device(rng.below(8)),
            0..12 => {
                let word = self.engine.env().and_then(|e| rng.pick(&e.words).cloned()).unwrap_or_default();
                let long = "a very long answer ".repeat(20);
                let texts =
                    ["", " ", "ma3", "mǎ", "ㄇㄚˇ", "我", "你好嗎？", "😀", "<b>", "12", &long, &word.w, &word.zy, &word.py, &word.en];
                for (p, e) in here.iter().filter(|(_, e)| e.is_text_field()) {
                    from.push(Try::Type(p.clone(), rng.pick(&texts).map(|s| s.to_string()).unwrap_or_default()));
                    let _ = e;
                }
                for (p, e) in &here {
                    let value = match (e.tag, e.get("type")) {
                        ("select", _) => {
                            let of: Vec<&str> = all(&e.kids[rng.below(e.kids.len())]).iter().filter_map(|(_, o)| o.get("value")).collect();
                            of.first().map(|v| v.to_string())
                        }
                        ("input", Some("checkbox")) => Some(rng.chance(0.5).to_string()),
                        ("input", Some("range")) => {
                            let at = |n, or| e.get(n).and_then(|v| v.parse::<f64>().ok()).unwrap_or(or);
                            let (min, max) = (at("min", 0.0), at("max", 100.0));
                            Some((min + (max - min) * rng.below(5) as f64 / 4.0).to_string())
                        }
                        _ => None,
                    };
                    from.extend(value.map(|v| Try::Set(p.clone(), v)));
                }
            }
            12..22 => {
                let keys = [
                    "Enter",
                    " ",
                    "Escape",
                    "ArrowRight",
                    "ArrowLeft",
                    "ArrowDown",
                    "ArrowUp",
                    "Backspace",
                    "1",
                    "2",
                    "3",
                    "4",
                    "a",
                    "m",
                    "s",
                ];
                let ids: Vec<&str> =
                    here.iter().filter(|(_, e)| is_control(e) || e.get("tabindex").is_some()).filter_map(|(_, e)| e.get("id")).collect();
                let at = if rng.chance(0.5) { rng.pick(&ids).map(|s| s.to_string()) } else { None };
                from.push(Try::Key(rng.pick(&keys).copied().unwrap_or("Enter"), at));
            }
            22..34 => {
                let of = |name: &str| -> Vec<String> { here.iter().filter_map(|(_, e)| e.get(name).map(str::to_string)).collect() };
                if let (Some(d), Some(z)) = (rng.pick(&of("data-drag")), rng.pick(&of("data-zone"))) {
                    from.push(Try::Drag(d.clone(), z.clone(), rng.below(6)));
                }
            }
            34..46 => {
                let pads: Vec<&str> = here.iter().filter(|(_, e)| e.handler(On::Down).is_some()).filter_map(|(_, e)| e.get("id")).collect();
                if let Some(id) = rng.pick(&pads) {
                    let [w, h] = self.canvas_size(id).unwrap_or([300.0, 300.0]);
                    let mut end = || [rng.f64() as f32 * w, rng.f64() as f32 * h];
                    let (a, b) = (end(), end());
                    let n = rng.below(9) + 1;
                    let pts = (0..=n).map(|i| i as f32 / n as f32).map(|k| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]).collect();
                    let kind = *rng.pick(&[PointerKind::Mouse, PointerKind::Touch, PointerKind::Pen]).unwrap_or(&PointerKind::Mouse);
                    from.push(Try::Draw(id.to_string(), pts, kind));
                }
            }
            46..52 => from = press(false),
            52..58 => from.push(Try::Wait([60.0, 400.0, 1500.0, 5000.0][rng.below(4)])),
            58..60 => return Try::Reload,
            60 => return Try::Online(rng.chance(0.7)),
            61 => {
                let word = self.engine.env().and_then(|e| rng.pick(&e.words).map(|w| w.w.clone())).unwrap_or_default();
                return Try::Other(word, rng.chance(0.5));
            }
            _ => {}
        }
        if from.is_empty() {
            from = press(true);
        }
        if from.is_empty() && !layer.is_empty() {
            from = press(false);
        }
        if from.is_empty() { Try::Wait(500.0) } else { from.swap_remove(rng.below(from.len())) }
    }

    fn attempt(&mut self, step: Try) {
        match step {
            Try::Press(p, _) => self.press_at(&p),
            Try::Type(p, value) => {
                self.fire(&p, On::Input, Event { value, ..Event::default() });
                self.did();
            }
            Try::Set(p, value) => {
                for on in [On::Input, On::Change] {
                    self.fire(&p, on, Event { checked: value == "true", value: value.clone(), ..Event::default() });
                }
                self.did();
            }
            Try::Key(key, at) => {
                if at.is_some() {
                    self.go_to(at);
                }
                self.key(key);
            }
            Try::Drag(payload, zone, index) => self.drag(&payload, &zone, index),
            Try::Draw(id, pts, kind) => self.draw_with(&id, &pts, kind, 0.5),
            Try::Wait(ms) => self.wait(ms),
            Try::Device(n) => self.device_says(n),
            Try::Online(yes) => {
                self.online(yes);
                self.check_screen();
            }
            Try::Other(word, right) => {
                let from = if A::META.slug == "listen-and-pick" { "write-from-memory" } else { "listen-and-pick" };
                self.other_result(from, Scored::new(word.clone()).right(right).word(&word));
                self.check_screen();
            }
            Try::Reload => {
                self.reload();
                self.check_screen();
            }
        }
    }

    fn device_says(&mut self, n: usize) {
        if self.mic.is_some() {
            let tone = |from: f32, to: f32| -> Vec<f32> {
                let mut turn = 0.0f32;
                (0..12_800)
                    .map(|i| {
                        turn += (from + (to - from) * i as f32 / 12_800.0) / 16_000.0;
                        (turn * std::f32::consts::TAU).sin() * 0.4
                    })
                    .collect()
            };
            let said = |samples: Vec<f32>| Mic::Done(Recording { rate: 16_000.0, samples: Rc::new(samples) });
            let m = match n {
                0 => Mic::Denied,
                1 => Mic::Unsupported("there is no microphone".into()),
                2 => said(vec![]),
                3 => said(vec![0.0; 16_000]),
                4 | 5 => said(tone(220.0, 140.0)),
                _ => said(tone(180.0, 180.0)),
            };
            self.mic(m);
            self.mic = None;
        } else if self.ear.is_some() {
            let word = self.engine.env().and_then(|e| e.words.first().map(|w| w.w.clone())).unwrap_or_default();
            let e = [Heard::Denied, Heard::Unsupported, Heard::Network, Heard::NoSpeech, Heard::Final(String::new())].into_iter().nth(n);
            self.heard(e.unwrap_or(Heard::Final(word)));
            self.ear = None;
        } else if self.eye.is_some() {
            self.photo(if n < 4 { Photo::Denied } else { Photo::Unsupported("there is no camera".into()) });
            self.eye = None;
        } else if !self.waiting.is_empty() {
            let _ = match n {
                0..3 => self.answer(Err(Fault::new(ErrorCode::NetworkNeeded, "there is no connection"))),
                3 => self.answer(Ok("")),
                4 => self.answer(Ok("[]")),
                _ => self.answer(Ok("{\"text\":3}")),
            };
        }
    }

    fn goes_on(&self) -> bool {
        let t = self.view();
        let list = all(&t);
        let stage = list.iter().find(|(_, e)| e.get("id") == Some("ts-stage")).map(|(p, _)| p.clone()).unwrap_or_default();
        let coming = !self.due.is_empty() || self.engine.animating() || !self.waiting.is_empty();
        let device = self.mic.is_some() || self.ear.is_some() || self.eye.is_some();
        coming
            || device
            || list
                .iter()
                .any(|(p, e)| p.starts_with(&stage) && !is_off(e) && (takes_a_press(e) || e.class.split(' ').any(|c| c == "closed")))
    }
}

fn is_off<N>(e: &El<N>) -> bool {
    e.is_disabled() || e.get("aria-disabled") == Some("true")
}

fn takes_a_press<N>(e: &El<N>) -> bool {
    (is_control(e) && e.get("data-word").is_none()) || e.handler(On::Down).is_some() || e.get("data-drag").is_some()
}

const NAMED: [&str; 40] = [
    "white",
    "black",
    "red",
    "green",
    "blue",
    "yellow",
    "orange",
    "purple",
    "pink",
    "brown",
    "gray",
    "grey",
    "gold",
    "silver",
    "navy",
    "teal",
    "olive",
    "maroon",
    "lime",
    "aqua",
    "fuchsia",
    "cyan",
    "magenta",
    "beige",
    "ivory",
    "tan",
    "coral",
    "crimson",
    "indigo",
    "violet",
    "khaki",
    "salmon",
    "tomato",
    "turquoise",
    "lightgray",
    "lightgrey",
    "darkgray",
    "darkgrey",
    "dimgray",
    "whitesmoke",
];

pub fn fixed_colour(css: &str) -> Option<&str> {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '#' | '(');
    css.split(|c: char| !part(c)).flat_map(|w| w.split_inclusive('(')).find(|w| {
        let hex = w.strip_prefix('#').is_some_and(|h| matches!(h.len(), 3 | 4 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit()));
        let made = ["rgb(", "rgba(", "hsl(", "hsla(", "hwb(", "lab(", "lch(", "oklab(", "oklch(", "color("].contains(w);
        hex || made || NAMED.contains(&w.to_ascii_lowercase().as_str())
    })
}

pub fn declared(css: &str) -> Vec<&str> {
    let css = css.split("*/").map(|p| p.split("/*").next().unwrap_or_default());
    css.flat_map(|p| p.split(['{', '}', ';'])).filter_map(|d| d.split_once(':')).map(|(_, v)| v).collect()
}

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_pack(path: &str) -> Option<String> {
    static CACHE: OnceLock<Mutex<BTreeMap<String, Option<String>>>> = OnceLock::new();
    CACHE
        .get_or_init(|| Mutex::new(BTreeMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(path.to_string())
        .or_insert_with(|| std::fs::read_to_string(root().join("packs").join(path)).ok())
        .clone()
}

fn pack_bytes(path: &str) -> Option<Rc<Vec<u8>>> {
    static CACHE: OnceLock<Mutex<BTreeMap<String, Option<Vec<u8>>>>> = OnceLock::new();
    CACHE
        .get_or_init(|| Mutex::new(BTreeMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(path.to_string())
        .or_insert_with(|| std::fs::read(root().join("packs").join(path)).ok())
        .clone()
        .map(Rc::new)
}

pub fn clip_ms(c: &Clip, rate: f32) -> f64 {
    280.0 * c.text.chars().count().max(1) as f64 / f64::from(rate.max(0.1))
}

pub fn all<N>(n: &Node<N>) -> Vec<(Path, &El<N>)> {
    fn go<'a, N>(n: &'a Node<N>, at: &mut Path, out: &mut Vec<(Path, &'a El<N>)>) {
        if let Node::El(e) = n {
            out.push((at.clone(), e));
            for (i, k) in e.kids.iter().enumerate() {
                at.push(i);
                go(k, at, out);
                at.pop();
            }
        }
    }
    let mut out = vec![];
    go(n, &mut vec![], &mut out);
    out
}

fn is_control<N>(e: &El<N>) -> bool {
    matches!(e.tag, "button" | "input" | "textarea" | "select" | "a" | "summary") || e.get("role") == Some("button")
}

fn holds_control<N>(n: &Node<N>) -> bool {
    n.el().is_some_and(|e| is_control(e) || e.kids.iter().any(holds_control))
}

pub fn text_of<N>(n: &Node<N>) -> String {
    match n {
        Node::Empty => String::new(),
        Node::Text(s) => s.to_string(),
        Node::El(e) if e.get("aria-hidden") == Some("true") => String::new(),
        Node::El(e) => {
            let mut out = String::new();
            for k in &e.kids {
                let t = text_of(k);
                let block = k.el().is_some_and(|k| !matches!(k.tag, "span" | "i" | "b" | "em" | "strong" | "small" | "a"));
                if block && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&t);
                if block && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            out
        }
    }
}

pub fn name_of<N>(e: &El<N>) -> String {
    if let Some(a) = e.get("aria-label") {
        return a.to_string();
    }
    let t: String = e.kids.iter().map(text_of).collect::<Vec<_>>().join(" ");
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { e.get("title").unwrap_or_default().to_string() } else { t }
}

fn unmarked<N>(n: &Node<N>, marked: bool) -> Vec<String> {
    match n {
        Node::Empty => vec![],
        Node::Text(s) => {
            if !marked && s.chars().any(ts_lang::script::is_han) {
                vec![s.to_string()]
            } else {
                vec![]
            }
        }
        Node::El(e) => {
            let m = marked || e.get("lang").is_some_and(|l| l.starts_with("zh"));
            e.kids.iter().flat_map(|k| unmarked(k, m)).collect()
        }
    }
}

impl<A: Applet> Drop for TestHost<A> {
    fn drop(&mut self) {
        if !std::thread::panicking()
            && !self.network.is_empty()
            && self.config.get("options").is_none()
            && self.config.get("packs").is_none()
        {
            panic!("the applet asked for {:?}", self.network);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Quiet;

    impl Applet for Quiet {
        type Msg = ();
        const META: Meta =
            Meta { no: 0, slug: "quiet", title: "Quiet", how: "Wait.", packs: &[], states: &["idle", "error"], keys: &[], note: "" };
        fn init(_: &mut Cx<()>, _: Option<Value>) -> Result<Self, Fault> {
            Ok(Quiet)
        }
        fn update(&mut self, _: (), _: &mut Cx<()>) {}
        fn view(&self, _: &Vx) -> Node<()> {
            div().text("quiet")
        }
        fn state(&self) -> &'static str {
            "idle"
        }
        fn save(&self) -> Value {
            json!({})
        }
    }

    #[test]
    fn another_applets_result_is_kept_in_the_shared_log() {
        let mut h = TestHost::<Quiet>::new();
        h.strict = false;
        h.other_result("listen-and-pick", Scored::new("w1").right(true).word("我"));
        let log = h.store().log();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].applet, "listen-and-pick");
        assert_eq!(log[0].note("word"), Some("我"));
        assert!(h.steps.iter().any(|s| s.act == "other" && s.name == "listen-and-pick"));
    }

    #[test]
    fn a_page_can_bring_its_own_head() {
        let mut h = TestHost::<Quiet>::with(json!({"bare": true}));
        assert!(!h.has_id("ts-help") && !h.has_id("ts-settings"));
        h.send(Root::Shell(ShellMsg::Help));
        assert!(h.has_id("ts-panel"), "the page opens the help itself");
        let kept = h.store().prefs();
        h.send(Root::Shell(ShellMsg::Look(Some(Ruby::Zhuyin), None)));
        assert_eq!((h.engine.shell.ruby(), h.engine.shell.theme()), (Ruby::Zhuyin, Theme::Auto));
        h.send(Root::Shell(ShellMsg::Look(None, Some(Theme::Dark))));
        assert_eq!((h.engine.shell.ruby(), h.engine.shell.theme()), (Ruby::Zhuyin, Theme::Dark));
        assert_eq!((h.store().prefs().ruby, h.store().prefs().theme), (kept.ruby, kept.theme), "the page keeps its own settings");
    }

    #[test]
    fn a_wrong_setup_stays_stopped() {
        for bad in [json!({"locale": "xx"}), json!({"vocab": {"version": 1, "source": "student", "items": []}})] {
            let mut h = TestHost::<Quiet>::with(bad);
            assert_eq!(h.errors()[0].code, ErrorCode::BadConfig);
            assert_eq!(h.controls().iter().filter(|c| *c == "Try again").count(), 0, "{:?}", h.controls());
            h.check_screen();
            h.send(Root::Shell(ShellMsg::Retry));
            assert_eq!((h.state(), h.ready()), ("error", 0), "the built-in list must not start in place of a wrong one");
        }
    }

    #[test]
    fn the_loading_screen_is_named_and_quiet() {
        let mut h = TestHost::<Quiet>::new();
        h.engine.load();
        assert_eq!(h.state(), "loading");
        assert!(h.text().contains("Loading"));
        assert_eq!(h.audit(), [r#"the state "loading" is not in META.states"#]);
    }

    #[test]
    fn fixed_colours_are_found() {
        for bad in ["#fff", "1px solid #1a2b3c", "rgb(0 0 0 / .1)", "red", "linear-gradient(var(--fg), oklch(50% 0 0))"] {
            assert!(fixed_colour(bad).is_some(), "{bad}");
        }
        for good in ["var(--red)", "currentColor", "color-mix(in srgb, var(--accent) 20%, transparent)", "nowrap", "url(#a1)", ""] {
            assert_eq!(fixed_colour(good), None, "{good}");
        }
        assert_eq!(declared("/* #fff */ .red #add { white-space: nowrap; color: var(--fg) }"), [" nowrap", " var(--fg) "]);
    }

    struct Breaks(u8);

    impl Applet for Breaks {
        type Msg = ();
        const META: Meta = Meta { slug: "breaks", ..Quiet::META };
        fn init(_: &mut Cx<()>, _: Option<Value>) -> Result<Self, Fault> {
            Ok(Breaks(0))
        }
        fn update(&mut self, _: (), _: &mut Cx<()>) {
            self.0 += 1;
        }
        fn view(&self, _: &Vx) -> Node<()> {
            btn("Go on").disabled(self.0 == 3).on_click(())
        }
        fn state(&self) -> &'static str {
            "idle"
        }
        fn save(&self) -> Value {
            json!(self.0)
        }
    }

    #[test]
    #[should_panic(expected = "nothing on the screen can be pressed")]
    fn a_walk_finds_a_dead_end() {
        (1..9).for_each(|seed| walk::<Breaks>("the built-in list", json!({}), seed));
    }

    #[test]
    fn nothing_uses_the_speech_of_the_device() {
        fn look(dir: &std::path::Path, found: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).expect("a folder of the repository").flatten() {
                let p = f.path();
                if p.is_dir() && f.file_name() != "target" {
                    look(&p, found);
                } else if p.extension().is_some_and(|e| e == "rs" || e == "toml") {
                    let t = std::fs::read_to_string(&p).unwrap_or_default().to_lowercase().replace(['_', '-'], "");
                    if t.contains(&["speech", "synthesis"].concat()) {
                        found.push(p.display().to_string());
                    }
                }
            }
        }
        let mut found = vec![];
        ["applets", "crates"].iter().for_each(|d| look(&root().join(d), &mut found));
        assert!(found.is_empty(), "{found:?}");
    }
}
