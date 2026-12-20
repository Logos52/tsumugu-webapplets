//! Plays an applet in a test, without a browser.
//!
//! [`TestHost`] loads the real data packs, shows the applet's screen as a tree, presses
//! controls by their visible name, types, draws, drags, waits, and records every event the
//! applet sends. Sound, recording and timers run on a clock that the test moves.
//!
//! ```ignore
//! let mut h = TestHost::<App>::new();
//! h.click("Start");
//! h.type_into("Your answer", "ma3");
//! h.click("Check");
//! assert_eq!(h.state(), "correct");
//! assert_eq!(h.results().len(), 1);
//! ```

use crate::app::*;
use crate::engine::{Engine, Out, Phase, Root, chain, find};
use crate::node::*;
use crate::shell::ShellMsg;
use crate::store::{Memory, Store};
use crate::types::*;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;

type M<A> = Root<<A as Applet>::Msg>;
type Hear<E, N> = Rc<dyn Fn(E) -> Option<N>>;
/// A request to the network: address, what was sent, and who waits for the answer.
type Asked<N> = (String, Option<String>, Hear<Result<String, Fault>, N>);

/// Thursday 17 December 2026, 10:00 in Taipei.
pub const START: f64 = 1_797_472_800_000.0;

enum Due<N> {
    Msg(u32, N),
    Sound(Sound, Hear<Sound, N>),
}

/// One thing the learner did, and what was true after it. The browser check repeats these
/// steps with real input and compares.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Step {
    /// click, type, set, key, drag, draw, wait, other or device.
    pub act: &'static str,
    /// Child indexes from the top of the applet's screen to the element.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<Path>,
    /// The element's spoken name, for messages.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// What was typed or chosen, or what the device did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// The zone a tile was dropped on, and the position in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    /// A drawn stroke, in the units of `size`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
    /// For a wait: milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<f64>,
    /// For `other`: the result that another applet logged.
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
    ready: usize,
    results: Vec<AppletResult>,
    completes: Vec<Value>,
    errors: Vec<Fault>,
    /// Everything played, in order.
    pub played: Vec<Play>,
    pub played_back: usize,
    pub sfx: Vec<Sfx>,
    pub fx: Vec<Fx>,
    pub downloads: Vec<(String, Rc<Vec<u8>>)>,
    pub printed: usize,
    /// Addresses asked for outside the data packs. It must stay empty unless the test
    /// configured an address.
    pub network: Vec<String>,
    broken_packs: BTreeMap<String, Option<String>>,
    /// What was done so far.
    pub steps: Vec<Step>,
    /// Checks the screen against the shared rules after every step. On by default.
    pub strict: bool,
}

/// A place on the screen: the indexes that lead to it.
pub type Path = Vec<usize>;

impl<A: Applet> Default for TestHost<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: Applet> TestHost<A> {
    /// Starts the applet with its default data, as on its own page.
    pub fn new() -> Self {
        Self::with(json!({}))
    }

    /// Starts the applet with a configuration, for example
    /// `json!({"ruby": "pinyin", "options": {"target": 3}})`. Random choices repeat between
    /// runs; give another `seed` for other choices.
    pub fn with(config: Value) -> Self {
        Self::build(config, BTreeMap::new())
    }

    /// Starts with one pack replaced by `text`, or missing when `text` is `None`.
    pub fn with_pack(name: &str, text: Option<&str>) -> Self {
        Self::build(json!({}), BTreeMap::from([(name.to_string(), text.map(str::to_string))]))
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
            ready: 0,
            results: vec![],
            completes: vec![],
            errors: vec![],
            played: vec![],
            played_back: 0,
            sfx: vec![],
            fx: vec![],
            downloads: vec![],
            printed: 0,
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
        if matches!(self.engine.phase, Phase::Loading) {
            self.load(wanted);
        }
    }

    fn load(&mut self, wanted: Vec<crate::engine::PackWanted>) {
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

    /// Closes the page and opens it again. The records stay; everything else is gone.
    pub fn reload(&mut self) {
        self.engine.save();
        let mut e = Engine::new(self.kv.clone(), 7);
        e.offset_min = self.engine.offset_min;
        e.online = self.engine.online;
        e.still = self.engine.still;
        self.engine = e;
        self.due.clear();
        self.mic = None;
        self.ear = None;
        self.eye = None;
        self.focus = None;
        self.boot();
    }

    /// Another applet logs a result, on the same device.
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
            Effect::Focus(id) => self.go_to(Some(id)),
            Effect::After { id, ms, msg } => self.at(ms, Due::Msg(id, msg)),
            Effect::Cancel(id) => self.due.retain(|(_, _, d)| !matches!(d, Due::Msg(i, _) if *i == id)),
            Effect::Play { what, on } => {
                self.hush();
                self.at(0.0, Due::Sound(Sound::Started, on.clone()));
                let mut t = 0.0;
                for (i, c) in what.clips.iter().enumerate() {
                    self.at(t, Due::Sound(Sound::At(i), on.clone()));
                    t += clip_ms(c, what.rate) + f64::from(what.gap);
                }
                self.at(t, Due::Sound(Sound::Ended, on));
                self.played.push(what);
            }
            Effect::PlayBack { what, on } => {
                self.hush();
                self.at(0.0, Due::Sound(Sound::Started, on.clone()));
                self.at(f64::from(what.seconds()) * 1000.0, Due::Sound(Sound::Ended, on));
                self.played_back += 1;
            }
            Effect::Hush => self.hush(),
            Effect::OpenMic { .. } => {}
            Effect::Record { on, .. } => {
                self.mic = Some(on.clone());
                self.hear(&on, Mic::Recording);
            }
            Effect::StopRecord => {}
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
                    let r = read_pack(p).ok_or_else(|| Fault::pack(p, "it is missing"));
                    self.hear(&on, r);
                }
                None => {
                    self.network.push(url.clone());
                    self.waiting.push_back((url, body, on));
                }
            },
            Effect::FetchFile { path, on } => {
                let m = match std::fs::read(root().join("packs").join(&path)) {
                    Ok(b) if self.engine.online => Loaded::Done(Rc::new(b)),
                    Ok(_) => Loaded::Failed(Fault::new(ErrorCode::NetworkNeeded, "there is no connection")),
                    Err(_) => Loaded::Failed(Fault::pack(&path, "it is missing")),
                };
                self.hear(&on, m);
            }
            Effect::Sfx(s) => self.sfx.push(s),
            Effect::Fx(f) => self.fx.push(f),
            Effect::Buzz(_) | Effect::Tell | Effect::Announce(_) => {}
            Effect::Print => self.printed += 1,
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

    /// Gives the applet a message directly. Prefer [`TestHost::click`] and the like.
    pub fn msg(&mut self, m: A::Msg) {
        self.send(Root::App(m));
    }

    // ------------------------------------------------------------ time

    /// Lets time pass: timers fire, sounds end, animations run.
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

    /// Waits until nothing is playing and no timer is left, at most `max_ms`.
    pub fn settle(&mut self, max_ms: f64) {
        let end = self.now + max_ms;
        while self.now < end && (!self.due.is_empty() || self.engine.animating()) {
            self.wait(50.0);
        }
    }

    /// Moves the date forward, as if the learner came back later, and loads the page again.
    pub fn days_later(&mut self, days: f64) {
        self.engine.save();
        self.now += days * 86_400_000.0;
        self.reload();
    }

    // ------------------------------------------------------------ what is on the screen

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
    /// The last message spoken to a screen reader.
    pub fn said(&self) -> String {
        self.engine.shell.said().to_string()
    }
    /// The word whose dictionary card is open.
    pub fn card(&self) -> Option<String> {
        self.engine.shell.card_word().map(str::to_string)
    }
    /// All text of the stage, the part between the title bar and the edge, in reading order.
    pub fn text(&self) -> String {
        let t = self.view();
        let stage = find(&t, &|e| e.get("id") == Some("ts-stage")).expect("no stage");
        text_of(stage)
    }
    /// All text of the whole applet, title bar, card and panels included.
    pub fn all_text(&self) -> String {
        text_of(&self.view())
    }
    pub fn shows(&self, s: &str) -> bool {
        self.text().contains(s)
    }
    pub fn has_id(&self, id: &str) -> bool {
        self.by_id(id).is_some()
    }
    /// Text inside the element with this id.
    pub fn text_in(&self, id: &str) -> String {
        let t = self.view();
        find(&t, &|e| e.get("id") == Some(id)).map(text_of).unwrap_or_else(|| panic!("no element with id {id:?}"))
    }
    /// An attribute of the element with this id. `class` works too.
    pub fn attr(&self, id: &str, name: &str) -> Option<String> {
        let t = self.view();
        let e = find(&t, &|e| e.get("id") == Some(id)).and_then(Node::el).unwrap_or_else(|| panic!("no element with id {id:?}"));
        if name == "class" { Some(e.class.clone()) } else { e.get(name).map(str::to_string) }
    }
    /// Names of every control that can be pressed or filled in, in reading order.
    pub fn controls(&self) -> Vec<String> {
        let t = self.view();
        all(&t).iter().filter(|(_, e)| is_control(e) && !e.is_disabled()).map(|(_, e)| name_of(e)).collect()
    }
    /// The drawing steps of the canvas with this id.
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

    /// Finds a control by name: exactly, else the only one that contains the text.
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

    // ------------------------------------------------------------ what the learner does

    /// Notes what is true after the last step.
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

    /// Writes the steps so far to `{name}.json` beside the applet's `Cargo.toml`.
    /// `cargo xtask check` repeats them in a browser with the mouse, with a finger and with
    /// the keyboard alone.
    pub fn keep(&self, name: &str) {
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
    /// When the focused control is gone or switched off, the focus goes to the element that
    /// asks for it with `data-focus`, else to the applet itself. The browser runtime does the same.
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

    /// Presses the control with this name: its `aria-label`, or else its text.
    pub fn click(&mut self, name: &str) {
        let p = self.control(name);
        self.press_at(&p);
    }
    /// Presses the element with this id.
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
    /// Taps a word in running text, which opens its dictionary card.
    pub fn tap_word(&mut self, w: &str) {
        let t = self.view();
        let p = all(&t).into_iter().find(|(_, e)| e.get("data-word") == Some(w)).map(|(p, _)| p);
        let p = p.unwrap_or_else(|| panic!("the word {w:?} cannot be tapped. State {}", self.state()));
        self.press_at(&p);
    }
    /// Replaces the text of the field with this label.
    pub fn type_into(&mut self, label: &str, value: &str) {
        let p = self.control(label);
        let t = self.view();
        self.go_to(chain(&t, &p).last().and_then(|e| e.get("id")).map(str::to_string));
        self.steps.push(Step { act: "type", path: Some(p.clone()), name: label.into(), text: Some(value.into()), ..Step::default() });
        self.fire(&p, On::Input, Event { value: value.into(), ..Event::default() });
        self.did();
    }
    /// Changes a checkbox, slider or list.
    pub fn set(&mut self, label: &str, value: &str) {
        let p = self.control(label);
        let checked = value == "true";
        self.steps.push(Step { act: "set", path: Some(p.clone()), name: label.into(), text: Some(value.into()), ..Step::default() });
        self.fire(&p, On::Change, Event { value: value.into(), checked, ..Event::default() });
        self.did();
    }
    /// Presses a key. It goes to the focused element, or to the applet when nothing has focus.
    pub fn key(&mut self, key: &str) {
        self.key_code(key, "");
    }
    /// Presses a physical key, for example `key_code("ㄆ", "KeyQ")`.
    pub fn key_code(&mut self, key: &str, code: &str) {
        let p = self.focus.clone().and_then(|id| self.by_id(&id)).or_else(|| self.by_id("ts-stage")).unwrap_or_default();
        let tree = self.view();
        let target = chain(&tree, &p);
        let pressable = target.last().is_some_and(|e| e.is_pressable() || e.get("role") == Some("button"));
        let tile = target.last().is_some_and(|e| e.get("data-drag").is_some());
        let ev = Event { key: key.into(), code: code.into(), ..Event::default() };
        self.steps.push(Step { act: "key", path: Some(p.clone()), key: key.into(), code: code.into(), ..Step::default() });
        self.fire(&p, On::Key, ev);
        if pressable && (key == "Enter" || key == " " && !tile) {
            // A browser presses a focused button on these keys. Space on a tile picks it up.
            self.press(&p);
        }
        self.did();
    }
    /// Moves the focus to the element with this id.
    pub fn focus(&mut self, id: &str) {
        assert!(self.has_id(id), "no element with id {id:?}");
        self.go_to(Some(id.into()));
    }
    /// Moves the focus and tells both elements, as a browser does.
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
    /// Drags something onto a zone. `index` is the position in the zone.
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
        self.fire(&p, On::Drop, Event { payload: payload.into(), index, ..Event::default() });
        self.did();
    }
    /// Moves a tile with the keyboard alone: Space on it, then Enter on the tile that should
    /// follow it, or on the zone itself to put it at the end.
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
    /// Payloads of everything that can be dragged.
    pub fn drags(&self) -> Vec<String> {
        let t = self.view();
        all(&t).iter().filter_map(|(_, e)| e.get("data-drag").map(str::to_string)).collect()
    }
    pub fn zones(&self) -> Vec<String> {
        let t = self.view();
        all(&t).iter().filter_map(|(_, e)| e.get("data-zone").map(str::to_string)).collect()
    }
    /// Draws one stroke on the canvas with this id, in the canvas's own units.
    pub fn draw(&mut self, id: &str, pts: &[[f32; 2]]) {
        self.draw_with(id, pts, PointerKind::Mouse, 0.5);
    }
    pub fn draw_with(&mut self, id: &str, pts: &[[f32; 2]], kind: PointerKind, pressure: f32) {
        assert!(!pts.is_empty());
        let path = self.by_id(id);
        let size = self.canvas_size(id);
        self.steps.push(Step { act: "draw", path, name: id.into(), points: pts.to_vec(), size, ..Step::default() });
        for (i, p) in pts.iter().enumerate() {
            let on = if i == 0 { On::Down } else { On::Move };
            self.pointer(id, on, *p, kind, pressure);
            self.now += 8.0;
        }
        self.pointer(id, On::Up, pts[pts.len() - 1], kind, pressure);
        self.did();
    }
    /// The logical size of the canvas with this id, or of the canvas inside the element.
    fn canvas_size(&self, id: &str) -> Option<[f32; 2]> {
        let t = self.view();
        let n = find(&t, &|e| e.get("id") == Some(id))?;
        find(n, &|e| e.canvas.is_some()).and_then(Node::el).and_then(|e| e.canvas.as_ref()).map(|c| [c.w, c.h])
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

    // ------------------------------------------------------------ what the device does

    /// The microphone hands over what was recorded.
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
    /// Answers the oldest request to an address outside the data packs. Returns what was sent.
    pub fn answer(&mut self, r: Result<&str, Fault>) -> Option<String> {
        let (_, body, on) = self.waiting.pop_front().expect("the applet did not ask the network");
        self.hear(&on, r.map(str::to_string));
        body
    }
    pub fn online(&mut self, yes: bool) {
        self.engine.online = yes;
    }

    // ------------------------------------------------------------ checks every applet must pass

    /// The exported records of this learner.
    pub fn export(&self) -> String {
        self.store().export(self.now)
    }
    pub fn import(&mut self, text: &str) {
        self.send(Root::Shell(ShellMsg::Import(text.into())));
    }

    /// Checks the current screen against the shared rules and returns what is wrong:
    /// every control has a name, ids are used once, pictures have a text, Chinese is marked
    /// as Chinese and is Traditional, and the state is one the applet declared.
    pub fn audit(&self) -> Vec<String> {
        let t = self.view();
        let mut bad = Vec::new();
        let list = all(&t);
        let mut ids = BTreeMap::new();
        for (_, e) in &list {
            if let Some(id) = e.get("id") {
                *ids.entry(id.to_string()).or_insert(0) += 1;
            }
            if is_control(e) && name_of(e).trim().is_empty() {
                bad.push(format!("a <{}> has no name: class {:?}, id {:?}", e.tag, e.class, e.get("id")));
            }
            if let (true, Some(a)) = (is_control(e), e.get("aria-label")) {
                let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
                let seen = plain(&e.kids.iter().map(text_of).collect::<String>());
                if !plain(a).contains(&seen) {
                    bad.push(format!("the control named {a:?} shows the text {seen:?}, which is not in its name"));
                }
            }
            if (e.canvas.is_some() || e.tag == "video") && e.get("aria-label").is_none() && e.get("aria-hidden").is_none() {
                bad.push(format!("a <{}> has no description", e.tag));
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

    /// Fails the test when [`TestHost::audit`] finds anything.
    #[track_caller]
    pub fn check_screen(&self) {
        let bad = self.audit();
        assert!(bad.is_empty(), "in state {:?}:\n- {}", self.state(), bad.join("\n- "));
    }
}

/// The shared checks that need no browser. Call it once from each applet's tests.
///
/// `play` plays the applet from its start screen to its end, as a learner would, with clicks,
/// keys, typing, drags and strokes. Its steps are written to `play.json` for the browser check.
#[track_caller]
pub fn shared_checks<A: Applet>(play: impl Fn(&mut TestHost<A>)) {
    shared_checks_with(json!({}), play);
}

/// A configuration with the first `n` words of `packs/vocab.json`, each with a recording: a
/// twentieth of a second of silence. For the tests of exercises with sound.
pub fn recorded(n: usize) -> Value {
    let url = format!("data:audio/wav;base64,UklGRrQBAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YZABAACA{}", "gICA".repeat(133));
    let mut list: Value = serde_json::from_str(&read_pack("vocab.json").expect("packs/vocab.json")).expect("vocab.json is JSON");
    let items = list["items"].as_array_mut().expect("the list has items");
    items.truncate(n);
    for w in items {
        w["audio"] = json!([{ "speaker": "test", "url": url }]);
    }
    json!({ "vocab": list })
}

/// A configuration with the words of `packs/vocab.json` and none of their recordings. For the
/// tests of what an exercise does without sound.
pub fn unrecorded() -> Value {
    let mut list: Value = serde_json::from_str(&read_pack("vocab.json").expect("packs/vocab.json")).expect("vocab.json is JSON");
    for w in list["items"].as_array_mut().expect("the list has items") {
        if let Some(w) = w.as_object_mut() {
            w.remove("audio");
        }
    }
    json!({ "vocab": list })
}

/// Like [`shared_checks`], with a configuration for the session that is played.
pub fn shared_checks_with<A: Applet>(config: Value, play: impl Fn(&mut TestHost<A>)) {
    let m = A::META;
    assert!((1..=114).contains(&m.no));
    assert!(!m.slug.is_empty() && m.slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "slug {:?}", m.slug);
    assert!(m.states.contains(&"error") && m.states.contains(&"idle"), "META.states needs idle and error");
    // The catalog says the same.
    let cat: Value = serde_json::from_str(&std::fs::read_to_string(root().join("catalog/applets.json")).expect("catalog/applets.json"))
        .expect("the catalog is JSON");
    let row = cat["applets"]
        .as_array()
        .and_then(|a| a.iter().find(|r| r["no"] == m.no))
        .unwrap_or_else(|| panic!("applet {} is not in the catalog", m.no));
    assert_eq!(row["slug"], m.slug, "slug in the catalog");
    assert_eq!(row["title"], m.title, "title in the catalog");
    // With a valid configuration it is ready.
    let h = TestHost::<A>::new();
    assert_eq!(h.errors(), &[], "no applet:error at the start");
    assert_eq!(h.ready(), 1, "applet:ready is sent once");
    h.check_screen();
    assert!(h.network.is_empty(), "requests outside the data packs: {:?}", h.network);
    // A missing or broken pack gives a readable error, never an empty screen.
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
    // A whole session. The state then goes through a reload and through the exported file.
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

/// The repository folder.
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_pack(path: &str) -> Option<String> {
    std::fs::read_to_string(root().join("packs").join(path)).ok()
}

/// About how long a recording takes.
pub fn clip_ms(c: &Clip, rate: f32) -> f64 {
    280.0 * c.text.chars().count().max(1) as f64 / f64::from(rate.max(0.1))
}

/// Every element with the path that leads to it, in reading order.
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

/// Text in reading order. Parts hidden from screen readers are left out.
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

/// The name a screen reader gives a control.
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
        // A test that plays an applet must not leave it asking for anything undeclared.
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

    /// The owner of this project wants no speech made while an applet runs: neither by the
    /// applets nor by the device. Every voice is a recording.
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
