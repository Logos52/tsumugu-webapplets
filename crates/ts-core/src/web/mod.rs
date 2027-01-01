mod dom;
mod drag;
mod element;
mod fx;
pub mod input;
pub mod js;
mod kv;
mod paint;
mod print;
mod sound;

use crate::app::*;
use crate::engine::{Engine, Make, Out, PackWanted, Phase, Root, chain};
use crate::erased::{AnyMsg, Erased};
use crate::node::{Event, Node, On, PointerKind, Rect, Sample};
use crate::shell::ShellMsg;
use crate::types::*;
use dom::{Dom, Patch};
use js::Listener;
use paint::Palette;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys as w;

pub use {js_sys, wasm_bindgen, web_sys};

const CSS: &str = include_str!("../style.css");
const LONGEST_WAIT: f64 = 12_000.0;
const FONTS: &str = include_str!("../../../../fonts/fonts.json");

const PINYIN: &str = "aāáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜ";
const ZHUYIN: &str = "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦㄧㄨㄩˊˇˋ˙，。？！「」";

const REHEARSAL: &str = r#"<div class="play"><div class="strip"><span class="count">1</span></div><div class="scene"><h2 class="ask">A</h2><span class="line big zh"><span class="cs"><span class="c pin"><span class="r">mǎ</span><span class="g">紙</span></span></span></span><span class="cells"><span class="cellbox pin"><span class="r">mǎ</span><span class="cell">紙</span></span></span><p class="en">A</p><small>A</small><input type="text" placeholder="ㄇㄚˇ"><button class="opt"><span class="tag">1</span>紙</button><div class="seg"><button>A</button></div></div><div class="dock"><div class="say"><p class="head">A</p><p>A</p></div><button class="btn">A</button><button class="go">A</button></div></div>"#;

const TAG: &str = "tsumugu-applet-";

pub fn register<A: Applet>() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            js::log_error(&info.to_string());
            element::hosts().iter().for_each(stopped);
        }));
        load_fonts();
    });
    element::define(&format!("{TAG}{}", A::META.slug), |host, early| Rt::begin(host, early, A::META, A::CSS, Erased::init::<A>));
}

fn stopped(host: &w::HtmlElement) {
    let name = host.tag_name().to_lowercase();
    let slug = name.strip_prefix(TAG).unwrap_or_default();
    let text = "This applet stopped because of an error in its program. Reload the page to go on. Your progress is kept.";
    if let Some(r) = host.shadow_root()
        && let Ok(Some(stage)) = r.query_selector("#ts-stage")
    {
        stage.set_text_content(Some(text));
        let _ = stage.set_attribute("role", "alert");
    }
    let _ = host.set_attribute("data-state", "error");
    emit(host, "applet:error", &json!({"applet": slug, "code": "unsupported", "message": text}));
}

fn load_fonts() {
    let base = folder("fonts/");
    let fonts: Vec<BTreeMap<String, String>> = serde_json::from_str(FONTS).unwrap_or_default();
    let set = js::get(&js::doc(), "fonts");
    let make: js_sys::Function = match js::get(&js::win(), "FontFace").dyn_into() {
        Ok(f) => f,
        Err(_) => return,
    };
    let here: BTreeSet<String> = js_sys::Array::from(&set)
        .iter()
        .filter_map(|f| js::get(&f, "family").as_string())
        .map(|f| f.trim_matches(['"', '\'']).to_string())
        .collect();
    for f in fonts {
        let g = |k: &str| f.get(k).cloned().unwrap_or_default();
        if here.contains(&g("family")) {
            continue;
        }
        let desc = js::object(&[("unicodeRange", g("range").into()), ("weight", g("weight").into()), ("display", "swap".into())]);
        let args = js_sys::Array::of3(&g("family").into(), &format!("url(\"{base}{}\")", g("file")).into(), &desc);
        if let Ok(face) = js_sys::Reflect::construct(&make, &args) {
            js::call(&set, "add", &[face]);
        }
    }
}

fn folder(name: &str) -> String {
    w::Url::new_with_base(&format!("../{name}"), &js::module_url()).map(|u| u.href()).unwrap_or_else(|_| format!("../{name}"))
}

include!(concat!(env!("OUT_DIR"), "/packs.rs"));

thread_local! {
    static OWN_PACKS: RefCell<HashMap<String, Rc<str>>> = RefCell::default();
}

type Text = std::pin::Pin<Box<dyn Future<Output = Result<Rc<str>, String>>>>;

fn own_pack(name: String) -> Text {
    Box::pin(async move {
        if let Some(have) = OWN_PACKS.with_borrow(|m| m.get(&name).cloned()) {
            return Ok(have);
        }
        let text: Rc<str> = fetch(pack_address(&format!("{name}.json"))).await?.into();
        OWN_PACKS.with_borrow_mut(|m| m.insert(name, text.clone()));
        Ok(text)
    })
}

fn their_pack(url: String) -> Text {
    Box::pin(async move { fetch(url).await.map(Into::into) })
}

pub fn packs_ahead(names: &[&str]) {
    for name in names {
        let job = own_pack(name.to_string());
        spawn_local(async move {
            let _ = job.await;
        });
    }
}

fn pack_address(path: &str) -> String {
    let of = path.split_inclusive('/').next().unwrap_or_default().trim_end_matches(".json");
    let version = PACKS.iter().find(|(name, _)| *name == of).map(|(_, hash)| format!("?v={hash}")).unwrap_or_default();
    format!("{}{path}{version}", folder("packs/"))
}

fn emit(host: &w::HtmlElement, name: &str, detail: &Value) {
    let d = js::parse(&detail.to_string());
    let init = w::CustomEventInit::new();
    init.set_bubbles(true);
    init.set_composed(true);
    init.set_detail(&d);
    if let Ok(e) = w::CustomEvent::new_with_event_init_dict(name, &init) {
        let _ = host.dispatch_event(&e);
    }
    let win = js::win();
    if let Ok(Some(up)) = win.parent()
        && up != win
    {
        let _ = up.post_message(&js::object(&[("type", name.into()), ("detail", d)]), "*");
    }
}

pub struct Port<M> {
    send: Rc<dyn Fn(M)>,
    root: w::ShadowRoot,
}

impl<M: 'static> Port<M> {
    pub fn send(&self, m: M) {
        (self.send)(m);
    }
    pub fn sender(&self) -> Rc<dyn Fn(M)> {
        self.send.clone()
    }
    pub fn element(&self, id: &str) -> Option<w::Element> {
        self.root.get_element_by_id(id)
    }
    pub fn reveal(&self, id: &str) {
        let Some(e) = self.element(id) else { return };
        let r = e.get_bounding_client_rect();
        let seen = |y: f64| {
            js::call(&self.root, "elementFromPoint", &[(r.left() + r.width() / 2.0).into(), y.into()])
                .and_then(|h| h.dyn_into::<w::Element>().ok())
                .is_some_and(|h| e.contains(Some(&h)))
        };
        if !seen(r.top() + 4.0) || !seen(r.bottom() - 4.0) {
            js::call(&e, "scrollIntoView", &[js::object(&[("block", "nearest".into())])]);
        }
    }
    pub(crate) fn map_from<P: 'static>(&self, f: Rc<dyn Fn(P) -> M>) -> Port<P> {
        let send = self.send.clone();
        Port { send: Rc::new(move |p| send(f(p))), root: self.root.clone() }
    }
}

const SITE_HEAD: f64 = 60.0;
const ROOM_FOR_A_RESULT: f64 = 330.0;

type Tree = Node<Root<AnyMsg>>;
type Observer = (w::ResizeObserver, Closure<dyn FnMut()>);
type OnFrame = Closure<dyn FnMut(f64)>;
type AfterPaint = Vec<Effect<Root<AnyMsg>>>;

struct Rt {
    slug: &'static str,
    host: w::HtmlElement,
    root: w::ShadowRoot,

    mount: w::Element,
    layer: w::Element,
    engine: RefCell<Engine<Erased>>,
    tree: RefCell<Tree>,
    dom: RefCell<Dom>,
    pal: RefCell<Palette>,
    pal_old: Cell<bool>,
    speaker: Rc<sound::Speaker>,
    recorder: Rc<input::Recorder>,
    ear: input::Ear,
    eye: Rc<input::Eye>,
    listeners: RefCell<Vec<Listener>>,
    observer: RefCell<Option<Observer>>,
    frame_fn: RefCell<Option<OnFrame>>,
    frame_due: Cell<bool>,
    frame_no: Cell<i32>,
    shown_at: Cell<f64>,
    put_off: Cell<bool>,
    heard_at: Cell<f64>,

    busy: Cell<bool>,
    dead: Cell<bool>,
    composing: Cell<bool>,

    start_no: Cell<u32>,
    config: RefCell<JsValue>,
    timers: RefCell<HashMap<u32, i32>>,
    focus: RefCell<Option<String>>,
    origin: RefCell<Option<w::Element>>,
    stop: RefCell<Option<w::Element>>,
    pressed: Cell<bool>,
    rehearsed: Cell<bool>,
    told: Cell<bool>,
    ruby_told: Cell<Option<Ruby>>,
    after: RefCell<AfterPaint>,
    drag: RefCell<Option<drag::Drag>>,

    dropped: RefCell<Option<dom::Places>>,

    held: RefCell<HashMap<i32, (Vec<usize>, w::DomRect)>>,
    swallow_click: Cell<bool>,
    save_due: Cell<bool>,
    ahead: RefCell<BTreeSet<String>>,
    letters: RefCell<BTreeSet<char>>,
    hurry: Cell<bool>,
    inputs: RefCell<Vec<(String, f64)>>,
    probe: Cell<bool>,
}

impl element::Instance for Rc<Rt> {
    fn set_config(&self, v: JsValue) {
        *self.config.borrow_mut() = v.clone();
        self.start(&to_json(&v));
    }
    fn config(&self) -> JsValue {
        self.config.borrow().clone()
    }
    fn suspend(&self) {
        self.engine.borrow_mut().save();
        self.quiet();
        self.dead.set(true);
        js::later(0.0, {
            let me = self.clone();
            move || {
                if me.dead.get() {
                    me.close();
                }
            }
        });
    }
    fn resume(&self) {
        self.dead.set(false);
        self.schedule();
    }
    fn host(&self) -> w::HtmlElement {
        self.host.clone()
    }
}

fn named<T: serde::de::DeserializeOwned>(of: &JsValue, name: &str) -> Option<T> {
    serde_json::from_value(js::get(of, name).as_string()?.into()).ok()
}

fn to_json(v: &JsValue) -> String {
    if v.is_undefined() || v.is_null() {
        return String::new();
    }
    v.as_string().unwrap_or_else(|| js_sys::JSON::stringify(v).ok().and_then(|s| s.as_string()).unwrap_or_default())
}

impl Rt {
    fn begin(host: w::HtmlElement, early: JsValue, meta: Meta, css: &str, init: Make<Erased>) -> Rc<dyn element::Instance> {
        let doc = js::doc();
        let root = host.shadow_root().unwrap_or_else(|| {
            host.attach_shadow(&w::ShadowRootInit::new(w::ShadowRootMode::Open)).expect("an element can hold a shadow root")
        });
        root.set_text_content(None);
        style(&root, &[CSS, css]);
        let make = |class: &str| {
            let e = doc.create_element("div").expect("div");
            e.set_class_name(class);
            let _ = root.append_child(&e);
            e
        };
        let mount = make("ts");
        let layer = make("fx");
        let _ = layer.set_attribute("aria-hidden", "true");
        let watch = make("watch");
        let _ = watch.set_attribute("aria-hidden", "true");
        let seed = (js_sys::Math::random() * 9.0e15) as u64;
        let engine = Engine::with(meta, init, kv::open(), seed);
        let tree = engine.view(js::now());
        let dom = Patch { doc: &doc, composing: false, changed: false, still: true }.create(&tree);
        let _ = mount.append_child(&dom.node);
        let rt = Rc::new(Rt {
            slug: meta.slug,
            host,
            root,
            mount,
            layer,
            engine: RefCell::new(engine),
            tree: RefCell::new(tree),
            dom: RefCell::new(dom),
            pal: RefCell::default(),
            pal_old: Cell::new(true),
            speaker: sound::Speaker::new(),
            recorder: Rc::default(),
            ear: input::Ear::default(),
            eye: Rc::default(),
            listeners: RefCell::default(),
            observer: RefCell::new(None),
            frame_fn: RefCell::new(None),
            frame_due: Cell::new(false),
            frame_no: Cell::new(0),
            shown_at: Cell::new(f64::NEG_INFINITY),
            put_off: Cell::new(false),
            heard_at: Cell::new(0.0),
            busy: Cell::new(false),
            dead: Cell::new(false),
            composing: Cell::new(false),
            start_no: Cell::new(0),
            config: RefCell::new(early.clone()),
            timers: RefCell::default(),
            focus: RefCell::default(),
            origin: RefCell::default(),
            stop: RefCell::default(),
            pressed: Cell::default(),
            rehearsed: Cell::default(),
            told: Cell::default(),
            ruby_told: Cell::default(),
            after: RefCell::default(),
            drag: RefCell::default(),
            dropped: RefCell::default(),
            held: RefCell::default(),
            swallow_click: Cell::new(false),
            save_due: Cell::new(false),
            ahead: RefCell::default(),
            letters: RefCell::default(),
            hurry: Cell::new(false),
            inputs: RefCell::default(),
            probe: Cell::new(false),
        });
        {
            let weak = Rc::downgrade(&rt);
            *rt.frame_fn.borrow_mut() = Some(Closure::new(move |t| {
                if let Some(me) = weak.upgrade() {
                    me.frame(t);
                }
            }));
        }
        rt.listen();
        if !early.is_undefined() {
            rt.start(&to_json(&early));
        } else if doc.ready_state() == "loading" {
            let me = rt.clone();
            let l = Listener::new(&doc, "DOMContentLoaded", move |_| me.start_from_page());
            rt.listeners.borrow_mut().push(l);
        } else {
            rt.start_from_page();
        }
        Rc::new(rt)
    }

    fn start_from_page(self: &Rc<Self>) {
        if self.start_no.get() > 0 {
            return;
        }
        let child = self.host.query_selector("script[type='application/json']").ok().flatten();
        self.start(&child.and_then(|c| c.text_content()).unwrap_or_default());
    }

    fn start(self: &Rc<Self>, json: &str) {
        self.quiet();
        {
            let mut e = self.engine.borrow_mut();
            e.offset_min = -js_sys::Date::new_0().get_timezone_offset();
            e.reach.set_online(js::win().navigator().on_line());
            e.still = media("(prefers-reduced-motion: reduce)");
            e.width = self.mount.client_width() as f32;
        }
        let (wanted, out) = self.engine.borrow_mut().configure(json);
        self.probe.set(self.engine.borrow().config().probe);
        if self.probe.get() {
            js::set(&self.host, "probe", &js_sys::Array::new());
        }
        self.take(out);
        self.load(wanted);
    }

    fn load(self: &Rc<Self>, wanted: Vec<PackWanted>) {
        let no = self.start_no.get() + 1;
        self.start_no.set(no);
        self.schedule();
        if !matches!(self.engine.borrow().phase, Phase::Loading) {
            return;
        }
        let me = self.clone();
        let left_out = |p: &PackWanted| p.given.is_none() && p.name == BOOK && PACKS.iter().all(|(name, _)| *name != BOOK);
        let wanted: Vec<PackWanted> = wanted.into_iter().filter(|p| !left_out(p)).collect();
        spawn_local(async move {
            let jobs: Vec<_> = wanted
                .iter()
                .map(|p| match &p.given {
                    Some(PackRef::Inline(v)) => Ok(v.to_string().into()),
                    Some(PackRef::Url(u)) => Err(their_pack(u.clone())),
                    None => Err(own_pack(p.name.clone())),
                })
                .collect();
            let mut packs: BTreeMap<String, Rc<str>> = BTreeMap::new();
            let mut bad = None;
            for (p, job) in wanted.iter().zip(jobs) {
                let text = match job {
                    Ok(t) => Ok(t),
                    Err(f) => f.await,
                };
                match text {
                    Ok(t) => {
                        packs.insert(p.name.clone(), t);
                    }
                    Err(e) => bad = bad.or(Some(Fault::pack(&p.name, e))),
                }
            }
            if me.start_no.get() != no || me.dead.get() {
                return;
            }
            let out = me.engine.borrow_mut().start(bad.map_or(Ok(packs), Err), js::now());
            me.take(out);
            me.schedule();
        });
    }

    fn post(self: &Rc<Self>, msgs: Vec<Root<AnyMsg>>) {
        if self.dead.get() {
            return;
        }
        for m in msgs {
            let now = js::now();
            self.heard_at.set(now);
            let out = self.engine.borrow_mut().send(m, now);
            self.take(out);
        }
        self.soon();
        if !self.save_due.replace(true) {
            let me = self.clone();
            js::later(250.0, move || {
                me.save_due.set(false);
                me.engine.borrow_mut().save();
            });
        }
    }

    fn sender<E: 'static>(self: &Rc<Self>, on: Rc<dyn Fn(E) -> Option<Root<AnyMsg>>>) -> Rc<dyn Fn(E)> {
        let weak = Rc::downgrade(self);
        let no = self.start_no.get();
        Rc::new(move |e| {
            if let Some(me) = weak.upgrade()
                && me.start_no.get() == no
                && let Some(m) = on(e)
            {
                me.post(vec![m]);
            }
        })
    }

    fn take(self: &Rc<Self>, out: Vec<Out<Root<AnyMsg>>>) {
        let slug = self.slug;
        for o in out {
            match o {
                Out::Ready => {
                    emit(&self.host, "applet:ready", &json!({"applet": slug, "version": env!("CARGO_PKG_VERSION")}));
                    self.sound_ahead();
                    self.font_ahead("--font-ui", PINYIN);
                    self.font_ahead("--font-zh", ZHUYIN);
                    if js::get(&js::get(&js::win().navigator(), "userActivation"), "hasBeenActive") == true {
                        self.first_press();
                    }
                }
                Out::Error(f) => emit(&self.host, "applet:error", &json!({"applet": slug, "code": f.code, "message": f.message})),
                Out::Restart => {
                    self.quiet();
                    let wanted = self.engine.borrow_mut().load();
                    self.load(wanted);
                }
                Out::Effect(e) => self.effect(e),
            }
        }
    }

    fn effect(self: &Rc<Self>, e: Effect<Root<AnyMsg>>) {
        match e {
            Effect::Result(r) => emit(&self.host, "applet:result", &serde_json::to_value(r).unwrap_or(Value::Null)),
            Effect::Complete(v) => {
                let mut d = json!({
                    "applet": self.slug,
                    "learnerId": self.engine.borrow().config().learner_id,
                    "at": crate::time::iso(js::now()),
                });
                if let (Some(d), Value::Object(v)) = (d.as_object_mut(), v) {
                    d.extend(v);
                }
                emit(&self.host, "applet:complete", &d);
            }
            Effect::Focus(id) => *self.focus.borrow_mut() = Some(id),
            Effect::After { id, ms, msg } => {
                let me = self.clone();
                let no = self.start_no.get();
                let t = js::later(ms, move || {
                    if me.timers.borrow_mut().remove(&id).is_some() && me.start_no.get() == no {
                        me.post(vec![msg]);
                    }
                });
                self.timers.borrow_mut().insert(id, t);
            }
            Effect::Cancel(id) => {
                if let Some(t) = self.timers.borrow_mut().remove(&id) {
                    js::win().clear_timeout_with_handle(t);
                }
            }
            Effect::Play { mut what, on } => {
                let packs = folder("packs/");
                for c in &mut what.clips {
                    if let Ok(u) = w::Url::new_with_base(&c.url, &packs) {
                        c.url = u.href();
                    }
                }
                self.speaker.play(what, self.sender(on));
                self.load_ahead();
            }
            Effect::PlayBack { what, on } => self.speaker.play_back(what, self.sender(on)),
            Effect::SoundOf { clip, on } => {
                let done = self.wait_for(&format!("sound:{}", clip.url));
                let tell = self.sender(on);
                let url = w::Url::new_with_base(&clip.url, &folder("packs/")).map_or(clip.url, |u| u.href());
                self.speaker.sound_of(url, move |r| {
                    tell(r);
                    done();
                });
            }
            Effect::Hush => self.speaker.hush(),
            Effect::Preload(clips) => {
                self.letters(&clips.iter().map(|c| c.text.as_str()).collect::<String>());
                self.ahead.borrow_mut().extend(clips.into_iter().map(|c| c.url));
                self.load_ahead();
            }
            Effect::Letters(text) => self.letters(&text),
            Effect::OpenMic { on } => self.recorder.prepare(self.sender(on)),
            Effect::Record { max_ms, on } => self.recorder.record(max_ms, self.sender(on)),
            Effect::StopRecord => self.recorder.stop(),
            Effect::Listen { on } => self.ear.listen(self.sender(on)),
            Effect::StopListen => self.ear.stop(),
            Effect::Camera { on } => self.eye.open(self.sender(on)),
            Effect::Snap { max_side, on } => self.eye.snap(&self.root, max_side, &self.sender(on)),
            Effect::StopCamera => self.eye.close(),
            Effect::PickPhoto { max_side, on } => input::pick_photo(max_side, self.sender(on)),
            Effect::Fetch { url, body, on } => {
                let tell = self.sender(on);
                let done = self.wait_for(&url);
                spawn_local(async move {
                    let r = match (url.strip_prefix("pack:"), body) {
                        (Some(p), _) => fetch(pack_address(p)).await.map_err(|e| Fault::pack(p, e)),
                        (None, b) => send(&url, b).await.map_err(|e| Fault::new(ErrorCode::NetworkNeeded, e)),
                    };
                    done();
                    tell(r);
                });
            }
            Effect::FetchFile { path, on } => {
                let tell = self.sender(on);
                let url = format!("{}{path}", folder("packs/"));
                spawn_local(async move {
                    let r = match file(&url, &tell).await {
                        Ok(b) => Loaded::Done(Rc::new(b)),
                        Err(e) => Loaded::Failed(Fault::pack(&path, e)),
                    };
                    tell(r);
                });
            }
            Effect::Sfx(s) => self.speaker.sfx(s),
            Effect::Buzz(ms) => {
                js::call(&js::win().navigator(), "vibrate", &[ms.into()]);
            }
            Effect::Print { pages, mm, on } => print::print(&pages, mm, self.sender(on)),
            Effect::Download { name, mime, bytes } => download(&name, mime, &bytes),
            Effect::Tell => {
                let init = w::CustomEventInit::new();
                init.set_detail(&self.host);
                if let Ok(e) = w::CustomEvent::new_with_event_init_dict("tsumugu:store", &init) {
                    let _ = js::win().dispatch_event(&e);
                }
            }
            e @ (Effect::Fx(_) | Effect::Web(_)) => self.after.borrow_mut().push(e),

            Effect::Report(_) | Effect::Fail(_) | Effect::Announce(_) | Effect::WordsFrom(_) => {}
        }
    }

    fn wait_for(self: &Rc<Self>, what: &str) -> impl FnOnce() + use<> {
        let reach = self.engine.borrow().reach.clone();
        reach.ask(what);
        let (me, what) = (self.clone(), what.to_string());
        let done = move || {
            let was = reach.loading();
            reach.settle(&what);
            if was && !reach.loading() {
                me.rehearse();
                me.schedule();
            }
        };
        if !self.hurry.replace(true) {
            let me = self.clone();
            js::later(LONGEST_WAIT, move || {
                me.hurry.set(false);
                me.engine.borrow().reach.stop_waiting();
                me.schedule();
            });
        }
        done
    }

    fn rehearse(&self) {
        if self.dead.get() || self.rehearsed.replace(true) {
            return;
        }
        let Some(stage) = self.root.query_selector(".stage").ok().flatten() else { return };
        let Ok(scene) = js::doc().create_element("div") else { return };
        let _ = scene.set_attribute("style", "position: absolute; inset: 0; visibility: hidden");
        scene.set_inner_html(REHEARSAL);
        let _ = stage.append_child(&scene);
        let _ = scene.get_bounding_client_rect();
        scene.remove();
    }

    fn sound_ahead(self: &Rc<Self>) {
        if sound::is_open() {
            return self.speaker.warm(0);
        }
        let (me, done) = (self.clone(), self.wait_for("sound"));
        js::after_the_next_frame(move || {
            if !me.dead.get() {
                me.speaker.make_ready();
                me.speaker.warm(0);
            }
            done();
        });
    }

    fn load_ahead(self: &Rc<Self>) {
        let reach = self.engine.borrow().reach.clone();
        if !reach.online() {
            return;
        }
        let packs = folder("packs/");
        let ahead: Vec<String> = std::mem::take(&mut *self.ahead.borrow_mut()).into_iter().filter(|url| !reach.has(url)).collect();
        for url in ahead {
            if let Ok(u) = w::Url::new_with_base(&url, &packs) {
                let (reach, done, me) = (reach.clone(), self.wait_for(&url), self.clone());
                self.speaker.preload(u.href(), move |ok| {
                    if ok {
                        reach.add(&url);
                    } else if !reach.online() {
                        me.ahead.borrow_mut().insert(url);
                    }
                    done();
                });
            }
        }
    }

    fn letters(self: &Rc<Self>, text: &str) {
        let new: String = {
            let mut have = self.letters.borrow_mut();
            text.chars().filter(|c| !c.is_ascii() && have.insert(*c)).collect()
        };
        if new.is_empty() {
            return;
        }
        self.font_ahead("--font-zh", &new);
    }

    fn font_ahead(self: &Rc<Self>, font: &str, text: &str) {
        let style = js::win().get_computed_style(&self.mount).ok().flatten();
        let family = style.and_then(|s| s.get_property_value(font).ok()).unwrap_or_default();
        let job = js::call(&js::get(&js::doc(), "fonts"), "load", &[format!("500 24px {family}").into(), text.into()]);
        let Some(job) = job.and_then(|p| p.dyn_into::<js_sys::Promise>().ok()) else { return };
        let done = self.wait_for(&format!("letters:{text}"));
        spawn_local(async move {
            let _ = JsFuture::from(job).await;
            done();
        });
    }

    fn quiet(&self) {
        self.speaker.hush();
        self.recorder.close();
        self.ear.stop();
        self.eye.close();
        for (_, t) in self.timers.borrow_mut().drain() {
            js::win().clear_timeout_with_handle(t);
        }
    }

    fn close(&self) {
        self.listeners.borrow_mut().clear();
        self.speaker.forget();
        if let Some((o, _)) = self.observer.borrow_mut().take() {
            o.disconnect();
        }
        let _ = js::win().cancel_animation_frame(self.frame_no.get());
        self.start_no.set(self.start_no.get() + 1);
    }

    fn schedule(&self) {
        if !self.dead.get()
            && !self.frame_due.replace(true)
            && let Some(f) = &*self.frame_fn.borrow()
        {
            self.frame_no.set(js::win().request_animation_frame(f.as_ref().unchecked_ref()).unwrap_or_default());
        }
    }

    fn soon(self: &Rc<Self>) {
        self.schedule();
        let me = Rc::downgrade(self);
        js::later(0.0, move || {
            if let Some(me) = me.upgrade()
                && me.frame_due.get()
            {
                let _ = js::win().cancel_animation_frame(me.frame_no.get());
                me.frame(js::win().performance().map_or(0.0, |p| p.now()));
            }
        });
    }

    fn frame(self: &Rc<Self>, t: f64) {
        self.frame_due.set(false);
        if self.dead.get() {
            return;
        }
        if crate::time::too_soon(self.shown_at.get(), t) {
            return self.schedule();
        }
        self.shown_at.set(t);
        let now = js::stamp(t).max(self.heard_at.get());
        if self.engine.borrow().animating() {
            let out = self.engine.borrow_mut().tick(now);
            self.take(out);
        }
        let active = self.root.active_element();
        let changed = {
            let engine = self.engine.borrow();
            let new = engine.view(now);
            let mut tree = self.tree.borrow_mut();
            let mut dom = self.dom.borrow_mut();
            let doc = js::doc();
            let dropped = self.dropped.take().filter(|_| !engine.still);
            let still = engine.still || dropped.is_some();
            let mut p = Patch { doc: &doc, composing: self.composing.get(), changed: false, still };
            self.busy.set(true);
            let before = dom.node.clone();
            p.patch(&tree, &new, &mut dom);
            if let Some(places) = dropped {
                dom::glide(&self.mount, &places);
            }
            debug_assert!(before == dom.node, "the frame around the applet is always the same element");
            self.busy.set(false);
            *tree = new;
            if self.pal_old.replace(false) {
                *self.pal.borrow_mut() = Palette::read(&self.mount);
                dom.surfaces(&mut |s| s.stale = true);
            }
            let pal = self.pal.borrow();
            let a_frame_later = !self.put_off.take();
            dom.surfaces(&mut |s| {
                if a_frame_later && s.is_new() {
                    self.put_off.set(true);
                } else {
                    s.paint(&pal);
                }
            });
            if self.put_off.get() {
                self.schedule();
            }
            if mirror(&self.host, "data-state", engine.state()) {
                self.layer.set_text_content(None);
                if engine.state() == "done" {
                    self.recorder.close();
                }
            }
            mirror(&self.host, "data-theme", theme_name(engine.shell.theme()));
            p.changed
        };
        self.eye.attach(&self.root);
        self.keep_stop();
        self.place_focus(active);
        self.show_verdict();
        let ruby = self.engine.borrow().shell.ruby();
        if self.ruby_told.replace(Some(ruby)).is_some_and(|was| was != ruby) {
            emit(&self.host, "applet:look", &json!({"ruby": ruby}));
        }
        for e in self.after.take() {
            match e {
                Effect::Fx(f) => {
                    fx::show(&f, &self.root);
                }
                Effect::Web(f) => {
                    let me = Rc::downgrade(self);
                    let send = move |m| {
                        if let Some(me) = me.upgrade() {
                            me.post(vec![m]);
                        }
                    };
                    f(&Port { send: Rc::new(send), root: self.root.clone() });
                }
                _ => {}
            }
        }
        if self.probe.get() {
            let list = js::get(&self.host, "probe");
            for (kind, at) in self.inputs.borrow_mut().drain(..) {
                if changed {
                    js::call(&list, "push", &[js::object(&[("kind", kind.into()), ("at", at.into()), ("shown", js::now().into())])]);
                }
            }
        }
        if self.engine.borrow().animating() {
            self.schedule();
        }
    }

    fn keep_stop(&self) {
        let gone = self.stop.borrow().as_ref().is_some_and(|e| !e.is_connected() || e.has_attribute("disabled"));
        if !gone {
            return;
        }
        self.stop.take();
        let Ok(groups) = self.root.query_selector_all("[data-roving]:not(:has([tabindex='0']:not(:disabled)))") else { return };
        for g in (0..groups.length()).filter_map(|i| groups.get(i)?.dyn_into::<w::Element>().ok()) {
            if let Ok(Some(e)) = g.query_selector("[tabindex='-1']:not(:disabled)") {
                let _ = e.set_attribute("tabindex", "0");
            }
        }
    }

    fn place_focus(&self, before: Option<w::Element>) {
        let focus = |e: &w::Element| {
            let top = e.get_bounding_client_rect().top();
            let half = js::win().inner_height().ok().and_then(|h| h.as_f64()).unwrap_or(0.0) / 2.0;
            let seen = e.id() == "ts-stage" && (0.0..half).contains(&top);
            js::call(e, "focus", &[js::object(&[("preventScroll", seen.into())])]);
        };

        let in_layer = |e: &w::Element| e.closest("[data-layer]").is_ok_and(|l| l.is_some());
        let held = |e: &w::Element| e.has_attribute("aria-busy");
        let wanted = self.focus.borrow_mut().take();
        if let Some(id) = &wanted
            && self.root.get_element_by_id(id).is_some_and(|e| held(&e))
        {
            *self.focus.borrow_mut() = wanted;
            return;
        }
        let to = match wanted.as_deref() {
            Some("") => self.origin.borrow_mut().take().filter(|e| e.is_connected()),
            Some(id) => self.root.get_element_by_id(id),
            None => None,
        };
        if let Some(e) = to {
            if in_layer(&e)
                && let Some(from) = before.filter(|b| !in_layer(b))
            {
                *self.origin.borrow_mut() = Some(from);
            }
            focus(&e);
            return;
        }

        let lost = before.is_some_and(|b| !b.is_connected() || b.has_attribute("disabled"));
        if lost {
            let next = self.root.query_selector("[data-layer] [data-focus], [data-focus], #ts-stage").ok().flatten();
            if let Some(e) = next {
                if held(&e) {
                    *self.focus.borrow_mut() = Some(e.id());
                } else {
                    focus(&e);
                }
            }
        }
    }

    fn show_verdict(&self) {
        let dock = self.root.query_selector(".dock:is(.ok, .bad, .info)").ok().flatten();
        let new = !self.told.replace(dock.is_some()) && self.pressed.get();
        let Some(dock) = dock.filter(|_| new) else { return };
        if let Some(e) = self.root.query_selector("[data-told]").ok().flatten() {
            let top = e.get_bounding_client_rect().top();
            if !(SITE_HEAD..js::height() - ROOM_FOR_A_RESULT).contains(&top) {
                js::call(&e, "scrollIntoView", &[js::object(&[("block", "start".into())])]);
            }
            return;
        }
        let style = js::win().get_computed_style(&dock).ok().flatten();
        if style.and_then(|s| s.get_property_value("position").ok()).as_deref() == Some("static") {
            js::call(&dock, "scrollIntoView", &[js::object(&[("block", "nearest".into())])]);
        }
    }

    fn above_the_keyboard(&self) {
        let view = js::get(&js::win(), "visualViewport");
        let of = |key: &str| js::get(&view, key).as_f64().unwrap_or_default();
        if of("height") > js::height() * 0.8 || of("scale") > 1.05 {
            return;
        }
        let typing = self.root.active_element().and_then(|e| e.closest("[data-typing]").ok().flatten());
        if let Some(e) = typing {
            let under = e.get_bounding_client_rect().bottom() + 12.0;
            js::win().scroll_by_with_x_and_y(0.0, under - of("offsetTop") - of("height"));
        }
    }

    fn listen(self: &Rc<Self>) {
        let mut all = Vec::new();
        let mut on = |target: &w::EventTarget, kind: &'static str, f: fn(&Rc<Self>, w::Event)| {
            let weak = Rc::downgrade(self);
            all.push(Listener::new(target, kind, move |e| {
                if let Some(me) = weak.upgrade()
                    && !me.dead.get()
                {
                    f(&me, e);
                }
            }));
        };
        let m: &w::EventTarget = &self.mount;
        on(m, "click", |me, e| me.on_click(&e));
        on(m, "input", |me, e| me.on_field(&e, On::Input));
        on(m, "change", |me, e| me.on_field(&e, On::Change));
        on(m, "keydown", |me, e| me.on_key(e.unchecked_ref(), None));
        on(m, "keyup", |_, e| {
            let own_space = |t: w::Element| t.has_attribute("data-drag") || t.has_attribute("data-code");
            let on_tile = e.target().and_then(|t| t.dyn_into::<w::Element>().ok()).is_some_and(own_space);
            if on_tile && js::get(&e, "key").as_string().as_deref() == Some(" ") {
                e.prevent_default();
            }
        });
        on(m, "compositionstart", |me, _| me.composing.set(true));
        on(m, "compositionend", |me, e| {
            me.composing.set(false);
            me.on_field(&e, On::Input);
        });
        on(m, "pointerdown", |me, e| me.on_pointer(e.unchecked_ref(), On::Down));
        on(m, "pointermove", |me, e| me.on_pointer(e.unchecked_ref(), On::Move));
        on(m, "pointerup", |me, e| me.on_pointer(e.unchecked_ref(), On::Up));
        on(m, "pointercancel", |me, e| me.on_pointer(e.unchecked_ref(), On::Cancel));
        on(m, "touchmove", |me, e| {
            let flick_would_swallow_the_next_tap = !me.held.borrow().is_empty() || me.drag.borrow().is_some();
            if flick_would_swallow_the_next_tap {
                e.prevent_default();
            }
        });
        on(m, "pointerover", |me, e| me.on_hover(e.unchecked_ref(), On::Enter));
        on(m, "pointerout", |me, e| me.on_hover(e.unchecked_ref(), On::Leave));
        on(m, "focusin", |me, e| {
            if let Some(t) = e.target().and_then(|t| t.dyn_into::<w::Element>().ok())
                && one_stop(&t)
            {
                *me.stop.borrow_mut() = Some(t);
            }
            me.on_plain(&e, On::Focus);
        });
        on(m, "focusout", |me, e| me.on_plain(&e, On::Blur));
        let win = js::win();
        let doc = js::doc();
        on(&win, "storage", |me, e| {
            let key = js::get(&e, "key").as_string();
            if key.is_none_or(|k| k.starts_with("tsumugu:")) {
                me.store_changed();
            }
        });
        on(&win, "tsumugu:store", |me, e| {
            if js::get(&e, "detail") != JsValue::from(me.host.clone()) {
                me.store_changed();
            }
        });
        for k in ["online", "offline"] {
            on(&win, k, |me, _| {
                me.engine.borrow().reach.set_online(js::win().navigator().on_line());
                me.load_ahead();
                me.schedule();
            });
        }
        if let Ok(view) = js::get(&win, "visualViewport").dyn_into::<w::EventTarget>() {
            on(&view, "resize", |me, _| me.above_the_keyboard());
        }
        on(&win, "pagehide", |me, _| {
            me.engine.borrow_mut().save();
        });
        on(&doc, "visibilitychange", |me, _| {
            if js::doc().visibility_state() == w::VisibilityState::Hidden {
                me.engine.borrow_mut().save();
                me.speaker.rest();
            } else {
                me.schedule();
            }
        });

        on(&win, "pointermove", |me, e| me.drag_move(e.unchecked_ref()));
        on(&win, "pointerup", |me, e| me.drag_end(e.unchecked_ref(), true));
        on(&win, "pointercancel", |me, e| me.drag_end(e.unchecked_ref(), false));
        on(&win, "message", |me, e| me.on_message(&e));
        on(&self.host, "tsumugu:look", |me, e| {
            let detail = js::get(&e, "detail");
            me.post(vec![Root::Shell(ShellMsg::Look(named(&detail, "ruby"), named(&detail, "theme")))]);
        });
        on(&self.host, "tsumugu:help", |me, _| me.post(vec![Root::Shell(ShellMsg::Help)]));
        on(&doc, "keydown", |me, e| {
            let Some(at) = e.target().and_then(|t| t.dyn_into::<w::Element>().ok()) else { return };
            if (me.host.has_attribute("standalone") || me.host.has_attribute("page-keys"))
                && me.hears(&at, &js::get(&e, "key").as_string().unwrap_or_default())
            {
                let stage = me.root.get_element_by_id("ts-stage");
                me.on_key(e.unchecked_ref(), stage);
            }
        });
        if let Some(w) = self.root.query_selector(".watch").ok().flatten() {
            on(&w, "transitionrun", |me, _| {
                me.pal_old.set(true);
                me.schedule();
            });
        }
        let fonts: w::EventTarget = js::get(&doc, "fonts").unchecked_into();
        on(&fonts, "loadingdone", |me, _| {
            me.pal_old.set(true);
            me.schedule();
        });
        for q in ["(prefers-reduced-motion: reduce)", "(prefers-color-scheme: dark)"] {
            if let Ok(Some(q)) = win.match_media(q) {
                on(&q, "change", |me, _| {
                    me.engine.borrow_mut().still = media("(prefers-reduced-motion: reduce)");
                    me.schedule();
                });
            }
        }
        drop(on);
        *self.listeners.borrow_mut() = all;

        let weak = Rc::downgrade(self);
        let f = Closure::<dyn FnMut()>::new(move || {
            if let Some(me) = weak.upgrade() {
                if let Ok(mut e) = me.engine.try_borrow_mut() {
                    e.width = me.mount.client_width() as f32;
                }
                if let Ok(mut d) = me.dom.try_borrow_mut() {
                    d.surfaces(&mut |s| s.resized());
                }
                me.schedule();
            }
        });
        if let Ok(o) = w::ResizeObserver::new(f.as_ref().unchecked_ref()) {
            o.observe(&self.mount);
            *self.observer.borrow_mut() = Some((o, f));
        }
    }

    fn store_changed(self: &Rc<Self>) {
        let out = self.engine.borrow_mut().store_changed(js::now());
        self.take(out);
        self.schedule();
    }

    fn on_message(self: &Rc<Self>, e: &w::Event) {
        let win = js::win();
        let up: JsValue = win.parent().ok().flatten().map_or(JsValue::NULL, Into::into);
        if up == JsValue::from(win) || js::get(e, "source") != up {
            return;
        }
        let data = js::get(e, "data");
        if js::get(&data, "type").as_string().as_deref() == Some("tsumugu:config") {
            let v =
                [js::get(&data, "config"), js::get(&data, "detail")].into_iter().find(|v| !v.is_undefined()).unwrap_or(JsValue::UNDEFINED);
            *self.config.borrow_mut() = v.clone();
            self.start(&to_json(&v));
        }
    }

    fn path(&self, e: &w::Event) -> Option<Vec<usize>> {
        self.path_of(&e.target()?.dyn_into::<w::Node>().ok()?)
    }
    fn path_of(&self, n: &w::Node) -> Option<Vec<usize>> {
        self.dom.try_borrow().ok()?.path_to(n)
    }

    fn fire(self: &Rc<Self>, path: &[usize], kind: On, ev: &Event, at: f64) -> bool {
        if self.busy.get() {
            return false;
        }
        let msgs = self.engine.borrow().route(&self.tree.borrow(), path, kind, ev);
        if msgs.is_empty() {
            return false;
        }
        if self.probe.get() && matches!(kind, On::Click | On::Key | On::Input | On::Change | On::Down | On::Move | On::Up | On::Drop) {
            self.inputs.borrow_mut().push((format!("{kind:?}").to_lowercase(), js::stamp(at)));
            self.speaker.asked.set(Some(at));
        }
        self.post(msgs);
        self.speaker.asked.set(None);
        true
    }

    fn rect(&self, el: &w::Element) -> Rect {
        let (r, o) = (el.get_bounding_client_rect(), self.mount.get_bounding_client_rect());
        Rect { x: (r.left() - o.left()) as f32, y: (r.top() - o.top()) as f32, w: r.width() as f32, h: r.height() as f32 }
    }
    fn room(&self) -> (f32, f32) {
        (self.mount.client_width() as f32, self.mount.client_height() as f32)
    }

    fn first_press(self: &Rc<Self>) {
        if self.pressed.replace(true) {
            return;
        }
        let me = self.clone();
        js::after_the_next_frame(move || {
            if !me.dead.get() {
                me.speaker.open();
            }
        });
    }

    fn on_click(self: &Rc<Self>, e: &w::Event) {
        if self.swallow_click.replace(false) {
            e.prevent_default();
            return;
        }
        let Some(path) = self.path(e) else { return };
        let word = e.target().and_then(|t| t.dyn_into::<w::Element>().ok()).and_then(|t| t.closest("[data-word]").ok().flatten());
        let ev = Event { rect: word.map(|w| self.rect(&w)).unwrap_or_default(), room: self.room(), ..Event::default() };
        self.fire(&path, On::Click, &ev, e.time_stamp());
    }

    fn on_field(self: &Rc<Self>, e: &w::Event, kind: On) {
        let Some(path) = self.path(e) else { return };
        let Some(el) = e.target().and_then(|t| t.dyn_into::<w::Element>().ok()) else { return };
        if let Some(i) = el.dyn_ref::<w::HtmlInputElement>()
            && i.type_() == "file"
        {
            let Some(f) = i.files().and_then(|l| l.get(0)).filter(|_| kind == On::Change) else { return };
            let (me, i) = (self.clone(), i.clone());
            spawn_local(async move {
                let text = JsFuture::from(f.text()).await.ok().and_then(|t| t.as_string()).unwrap_or_default();
                i.set_value("");
                me.fire(&path, On::Change, &Event { value: text, ..Event::default() }, 0.0);
            });
            return;
        }
        let checked = el.dyn_ref::<w::HtmlInputElement>().is_some_and(|i| i.checked());
        let ev = Event { value: dom::get_value(&el).unwrap_or_default(), checked, ..Event::default() };
        self.fire(&path, kind, &ev, e.time_stamp());
    }

    fn hears(&self, at: &w::Element, key: &str) -> bool {
        let inside = |e: &w::Element, of: &str| e.closest(of).ok().flatten().is_some();
        if inside(&self.host, "[inert]") || js::doc().query_selector("dialog[open]").ok().flatten().is_some() {
            return false;
        }
        let own = at == self.host.unchecked_ref::<w::Element>();
        let typing = inside(at, "input:not([type=radio], [type=checkbox]), textarea, select, [contenteditable]");
        let busy = inside(at, "button, a, input, summary, [role=slider], [role=button], [tabindex='0']");
        let types = key.chars().count() == 1 && key != " ";
        !own && !typing && (types || !busy)
    }

    fn on_key(self: &Rc<Self>, e: &w::KeyboardEvent, at: Option<w::Element>) {
        if e.is_composing() || e.key_code() == 229 {
            return;
        }
        self.first_press();
        let target = at.or_else(|| e.target().and_then(|t| t.dyn_into::<w::Element>().ok()));
        let Some(target) = target else { return };
        let ev = Event {
            key: e.key(),
            code: e.code(),
            shift: e.shift_key(),
            command: e.ctrl_key() || e.alt_key() || e.meta_key(),
            repeat: e.repeat(),
            ..Event::default()
        };
        if !ev.command && self.rove(&target, &ev.key) {
            e.prevent_default();
            return;
        }
        let Some(path) = self.path_of(&target) else { return };
        if self.fire(&path, On::Key, &ev, e.time_stamp()) {
            e.prevent_default();
            return;
        }

        let pressed = (ev.key == "Enter" || ev.key == " ") && !ev.command;
        if pressed && target.get_attribute("role").as_deref() == Some("button") && target.tag_name() != "BUTTON" {
            let ev = Event { rect: self.rect(&target), room: self.room(), ..Event::default() };
            self.fire(&path, On::Click, &ev, e.time_stamp());
            e.prevent_default();
        }
    }

    fn rove(&self, at: &w::Element, key: &str) -> bool {
        let step: i32 = match key {
            "ArrowRight" | "ArrowDown" => 1,
            "ArrowLeft" | "ArrowUp" => -1,
            "Home" => i32::MIN,
            "End" => i32::MAX,
            _ => return false,
        };
        let Some(list) = group(at) else { return false };
        let n = list.length() as i32;
        let Some(here) = (0..n).find(|i| list.get(*i as u32).as_ref() == Some(at.as_ref())) else { return false };
        let Some(to) = crate::reconcile::rove_to(here, n, step) else { return false };
        if let Some(e) = list.get(to as u32) {
            let _ = e.unchecked_ref::<w::HtmlElement>().focus();
        }
        true
    }

    fn on_plain(self: &Rc<Self>, e: &w::Event, kind: On) {
        if self.busy.get() {
            return;
        }
        if let Some(p) = self.path(e) {
            self.fire(&p, kind, &Event::default(), e.time_stamp());
        }
    }

    fn on_hover(self: &Rc<Self>, e: &w::PointerEvent, kind: On) {
        if self.busy.get() || e.pointer_type() != "mouse" {
            return;
        }
        let Some(path) = self.path(e) else { return };

        let inside = {
            let tree = self.tree.borrow();
            let c = chain(&tree, &path);
            let Some(i) = c.iter().rposition(|x| x.handler(kind).is_some()) else { return };
            let el = self.dom.borrow().at(&path[..i.min(path.len())]).node.clone();
            e.related_target().and_then(|t| t.dyn_into::<w::Node>().ok()).is_some_and(|t| el.contains(Some(&t)))
        };
        if !inside {
            self.fire(&path, kind, &Event::default(), e.time_stamp());
        }
    }

    fn on_pointer(self: &Rc<Self>, e: &w::PointerEvent, kind: On) {
        if self.busy.get() {
            return;
        }
        if kind == On::Down {
            self.first_press();
        }
        let id = e.pointer_id();
        if kind == On::Down {
            self.swallow_click.set(false);
            if e.button() != 0 {
                return;
            }
            if self.drag_start(e) {
                return;
            }
            let Some(path) = self.path(e) else { return };
            let tree = self.tree.borrow();
            let Some(i) = chain(&tree, &path).iter().rposition(|x| x.handler(On::Down).is_some() && !x.is_disabled()) else { return };
            let at = path[..i.min(path.len())].to_vec();
            let el: w::Element = self.dom.borrow().at(&at).node.clone().unchecked_into();
            drop(tree);
            let _ = el.set_pointer_capture(id);
            self.held.borrow_mut().insert(id, (at, el.get_bounding_client_rect()));

            e.prevent_default();
        }
        let Some((path, rect)) = self.held.borrow().get(&id).cloned() else { return };
        if matches!(kind, On::Up | On::Cancel) {
            self.held.borrow_mut().remove(&id);
        }
        let el: w::Element = self.dom.borrow().at(&path).node.clone().unchecked_into();
        let (uw, uh) = self.units(&path, &el, &rect);
        let pen = e.pointer_type() == "pen";
        let sample = |p: &w::PointerEvent| Sample {
            x: ((f64::from(p.client_x()) - rect.left()) / rect.width().max(1.0) * uw) as f32,
            y: ((f64::from(p.client_y()) - rect.top()) / rect.height().max(1.0) * uh) as f32,
            t: js::stamp(p.time_stamp()),
            pressure: p.pressure(),
        };

        let mut at: Vec<Sample> = if kind == On::Move {
            js::call(e, "getCoalescedEvents", &[])
                .map(|l| js_sys::Array::from(&l).iter().map(|p| sample(p.unchecked_ref())).collect())
                .unwrap_or_default()
        } else {
            vec![]
        };
        if at.is_empty() {
            at.push(sample(e));
        }
        let kind_of = match e.pointer_type().as_str() {
            "pen" => PointerKind::Pen,
            "touch" => PointerKind::Touch,
            _ => PointerKind::Mouse,
        };
        debug_assert!(pen == (kind_of == PointerKind::Pen));
        let ev = Event { pointer: id, kind: kind_of, at, room: self.room(), ..Event::default() };
        self.fire(&path, kind, &ev, e.time_stamp());
    }

    fn units(&self, path: &[usize], el: &w::Element, rect: &w::DomRect) -> (f64, f64) {
        let tree = self.tree.borrow();
        let c = chain(&tree, path);
        if let Some(v) = c.last().and_then(|e| e.canvas.as_ref()) {
            return (f64::from(v.w), f64::from(v.h));
        }
        if let Some(v) = el.get_attribute("viewBox") {
            let n: Vec<f64> = v.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if let [_, _, w, h] = n[..] {
                return (w, h);
            }
        }
        (rect.width(), rect.height())
    }
}

fn group(at: &w::Element) -> Option<w::NodeList> {
    let all = at.closest("[data-roving]").ok()??;
    let kind = if at.has_attribute("data-word") {
        "[data-word]"
    } else {
        "button:not(:disabled), a[href], [role=button], [role=option], [role=radio]"
    };
    all.query_selector_all(kind).ok().filter(|_| at.matches(kind).unwrap_or(false))
}

fn one_stop(at: &w::Element) -> bool {
    let Some(list) = group(at) else { return false };
    for i in 0..list.length() {
        if let Some(e) = list.get(i).and_then(|n| n.dyn_into::<w::Element>().ok()) {
            let _ = e.set_attribute("tabindex", if e == *at { "0" } else { "-1" });
        }
    }
    true
}

fn media(q: &str) -> bool {
    js::win().match_media(q).ok().flatten().is_some_and(|m| m.matches())
}

fn theme_name(t: Theme) -> &'static str {
    match t {
        Theme::Auto if media("(prefers-color-scheme: dark)") => "dark",
        Theme::Auto | Theme::Light => "light",
        Theme::Dark => "dark",
    }
}

fn mirror(el: &w::HtmlElement, name: &str, v: &str) -> bool {
    let new = el.get_attribute(name).as_deref() != Some(v);
    if new {
        let _ = el.set_attribute(name, v);
    }
    new
}

fn style(root: &w::ShadowRoot, css: &[&str]) {
    let text = css.concat();
    let sheet = js::get(&js::win(), "CSSStyleSheet")
        .dyn_into::<js_sys::Function>()
        .ok()
        .and_then(|f| js_sys::Reflect::construct(&f, &js_sys::Array::new()).ok())
        .filter(|s| js::call(s, "replaceSync", &[text.as_str().into()]).is_some());
    if let Some(s) = sheet {
        js::set(root, "adoptedStyleSheets", &js_sys::Array::of1(&s));
    } else if let Ok(e) = js::doc().create_element("style") {
        e.set_text_content(Some(&text));
        let _ = root.append_child(&e);
    }
}

async fn fetch(url: String) -> Result<String, String> {
    let mut last = String::new();
    for wait in [0.0, 700.0] {
        if wait > 0.0 {
            let _ = JsFuture::from(js::sleep(wait)).await;
        }
        match send(&url, None).await {
            Ok(t) => return Ok(t),
            Err(e) => last = e,
        }
    }
    Err(last)
}

async fn send(url: &str, body: Option<String>) -> Result<String, String> {
    let init = w::RequestInit::new();
    if let Some(b) = &body {
        init.set_method("POST");
        init.set_body(&b.as_str().into());
        init.set_headers(&js::object(&[("content-type", "application/json".into())]));
    }
    let r = JsFuture::from(js::win().fetch_with_str_and_init(url, &init)).await.map_err(|_| "it could not be downloaded".to_string())?;
    let r: w::Response = r.unchecked_into();
    if !r.ok() {
        return Err(format!("the server answered {}", r.status()));
    }
    let t =
        JsFuture::from(r.text().map_err(|_| "it could not be read".to_string())?).await.map_err(|_| "it could not be read".to_string())?;
    t.as_string().ok_or_else(|| "it is not text".into())
}

async fn file(url: &str, tell: &Rc<dyn Fn(Loaded)>) -> Result<Vec<u8>, String> {
    let bytes = async |r: &JsValue| -> Option<Vec<u8>> {
        let b = JsFuture::from(js::call(r, "arrayBuffer", &[])?.dyn_into::<js_sys::Promise>().ok()?).await.ok()?;
        Some(js_sys::Uint8Array::new(&b).to_vec())
    };
    let promise = async |v: Option<JsValue>| JsFuture::from(v?.dyn_into::<js_sys::Promise>().ok()?).await.ok();

    let caches = js::get(&js::win(), "caches");
    let store = if caches.is_undefined() { None } else { promise(js::call(&caches, "open", &["tsumugu".into()])).await };
    if let Some(s) = &store
        && let Some(hit) = promise(js::call(s, "match", &[url.into()])).await
        && !hit.is_undefined()
        && let Some(b) = bytes(&hit).await
    {
        return Ok(b);
    }
    let r = JsFuture::from(js::win().fetch_with_str(url)).await.map_err(|_| "it could not be downloaded".to_string())?;
    let r: w::Response = r.unchecked_into();
    if !r.ok() {
        return Err(format!("the server answered {}", r.status()));
    }
    let of = r.headers().get("content-length").ok().flatten().and_then(|n| n.parse().ok()).unwrap_or(0);
    let reader = js::call(&js::get(&r, "body"), "getReader", &[]).ok_or("it could not be read")?;
    let mut all: Vec<u8> = Vec::with_capacity(of);
    loop {
        let part = promise(js::call(&reader, "read", &[])).await.ok_or("the download stopped")?;
        if js::get(&part, "done").is_truthy() {
            break;
        }
        all.extend(js_sys::Uint8Array::new(&js::get(&part, "value")).to_vec());
        tell(Loaded::Part { got: all.len(), of });
    }
    if let Some(s) = &store
        && let Ok(keep) = w::Response::new_with_opt_u8_array(Some(&mut all.clone()))
    {
        let _ = promise(js::call(s, "put", &[url.into(), keep.into()])).await;
    }
    Ok(all)
}

fn download(name: &str, mime: &str, bytes: &[u8]) {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let bag = w::BlobPropertyBag::new();
    bag.set_type(mime);
    let Ok(blob) = w::Blob::new_with_u8_array_sequence_and_options(&parts, &bag) else { return };
    let Ok(url) = w::Url::create_object_url_with_blob(&blob) else { return };
    if let Ok(a) = js::doc().create_element("a") {
        let a: w::HtmlAnchorElement = a.unchecked_into();
        a.set_href(&url);
        a.set_download(name);
        a.click();
    }
    js::later(30_000.0, move || {
        let _ = w::Url::revoke_object_url(&url);
    });
}
