//! Runs an applet in a browser.

mod dom;
mod drag;
mod element;
mod fx;
pub mod input;
pub mod js;
mod kv;
mod paint;
mod sound;

use crate::app::*;
use crate::engine::{Engine, Out, PackWanted, Phase, Root, chain};
use crate::node::{Event, Node, On, PointerKind, Rect, Sample};
use crate::types::*;
use dom::{Dom, Patch};
use js::Listener;
use paint::Palette;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys as w;

pub use {js_sys, wasm_bindgen, web_sys};

const CSS: &str = include_str!("../style.css");
const FONTS: &str = include_str!("../../../../fonts/fonts.json");

/// Defines the applet's element. Called once when the module loads.
pub fn register<A: Applet>() {
    std::panic::set_hook(Box::new(|info| {
        js::log_error(&info.to_string());
        for h in element::hosts() {
            stopped(&h, A::META.slug);
        }
    }));
    load_fonts();
    element::define(&format!("tsumugu-applet-{}", A::META.slug), |host, early| Rt::<A>::begin(host, early));
}

/// Shows that the applet broke. Everything in Rust has stopped, so this only writes text.
fn stopped(host: &w::HtmlElement, slug: &str) {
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

/// Fonts must be added to the page: browsers ignore font rules inside a shadow root.
fn load_fonts() {
    let base = folder("fonts/");
    let fonts: Vec<BTreeMap<String, String>> = serde_json::from_str(FONTS).unwrap_or_default();
    let set = js::get(&js::doc(), "fonts");
    let make: js_sys::Function = match js::get(&js::win(), "FontFace").dyn_into() {
        Ok(f) => f,
        Err(_) => return,
    };
    for f in fonts {
        let g = |k: &str| f.get(k).cloned().unwrap_or_default();
        let desc = js::object(&[("unicodeRange", g("range").into()), ("weight", g("weight").into()), ("display", "swap".into())]);
        let args = js_sys::Array::of3(&g("family").into(), &format!("url(\"{base}{}\")", g("file")).into(), &desc);
        if let Ok(face) = js_sys::Reflect::construct(&make, &args) {
            js::call(&set, "add", &[face]);
        }
    }
}

/// Address of a folder beside the applet's own folder, such as `packs/`.
fn folder(name: &str) -> String {
    w::Url::new_with_base(&format!("../{name}"), &js::module_url()).map(|u| u.href()).unwrap_or_else(|_| format!("../{name}"))
}

/// The version mark of this build, so that a new build does not read old files.
fn version() -> String {
    js::module_url().split_once('?').map(|(_, q)| format!("?{q}")).unwrap_or_default()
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

/// Lets an applet reach the page for work the runtime does not do, such as WebGL.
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
    pub(crate) fn map_from<P: 'static>(&self, f: Rc<dyn Fn(P) -> M>) -> Port<P> {
        let send = self.send.clone();
        Port { send: Rc::new(move |p| send(f(p))), root: self.root.clone() }
    }
}

type Tree<A> = Node<Root<<A as Applet>::Msg>>;
type Observer = (w::ResizeObserver, Closure<dyn FnMut()>);
type OnFrame = Closure<dyn FnMut(f64)>;
type AfterPaint<A> = Vec<Effect<Root<<A as Applet>::Msg>>>;

struct Rt<A: Applet> {
    host: w::HtmlElement,
    root: w::ShadowRoot,
    /// Holds the applet's screen.
    mount: w::Element,
    layer: w::Element,
    engine: RefCell<Engine<A>>,
    tree: RefCell<Tree<A>>,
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
    /// The tree is being changed. Events the change itself causes are ignored.
    busy: Cell<bool>,
    dead: Cell<bool>,
    composing: Cell<bool>,
    /// Number of the current start. Packs that arrive for an older start are dropped.
    start_no: Cell<u32>,
    config: RefCell<JsValue>,
    timers: RefCell<HashMap<u32, i32>>,
    focus: RefCell<Option<String>>,
    after: RefCell<AfterPaint<A>>,
    drag: RefCell<Option<drag::Drag>>,
    /// The tile that was dropped since the last frame, and where.
    dropped: RefCell<Option<(String, (f64, f64))>>,
    /// The element that a pressed pointer belongs to, with its place on the page.
    held: RefCell<HashMap<i32, (Vec<usize>, w::DomRect)>>,
    swallow_click: Cell<bool>,
    save_due: Cell<bool>,
    fx_no: Cell<u64>,
    inputs: RefCell<Vec<(String, f64)>>,
    probe: Cell<bool>,
}

impl<A: Applet> element::Instance for Rc<Rt<A>> {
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

fn to_json(v: &JsValue) -> String {
    if v.is_undefined() || v.is_null() {
        return String::new();
    }
    v.as_string().unwrap_or_else(|| js_sys::JSON::stringify(v).ok().and_then(|s| s.as_string()).unwrap_or_default())
}

impl<A: Applet> Rt<A> {
    fn begin(host: w::HtmlElement, early: JsValue) -> Rc<dyn element::Instance> {
        let doc = js::doc();
        let root = host.shadow_root().unwrap_or_else(|| {
            host.attach_shadow(&w::ShadowRootInit::new(w::ShadowRootMode::Open)).expect("an element can hold a shadow root")
        });
        root.set_text_content(None);
        style(&root, &[CSS, A::CSS]);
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
        let engine = Engine::new(kv::open(), seed);
        let tree = engine.view(js::now());
        let dom = Patch { doc: &doc, composing: false, changed: false, still: true, dropped: None }.create(&tree);
        let _ = mount.append_child(&dom.node);
        let rt = Rc::new(Rt::<A> {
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
            busy: Cell::new(false),
            dead: Cell::new(false),
            composing: Cell::new(false),
            start_no: Cell::new(0),
            config: RefCell::new(early.clone()),
            timers: RefCell::default(),
            focus: RefCell::default(),
            after: RefCell::default(),
            drag: RefCell::default(),
            dropped: RefCell::default(),
            held: RefCell::default(),
            swallow_click: Cell::new(false),
            save_due: Cell::new(false),
            fx_no: Cell::new(seed),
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
            // The element's own JSON child has not been read by the browser yet.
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

    /// Takes a configuration and loads the packs it needs.
    fn start(self: &Rc<Self>, json: &str) {
        self.quiet();
        {
            let mut e = self.engine.borrow_mut();
            e.offset_min = -js_sys::Date::new_0().get_timezone_offset();
            e.online = js::win().navigator().on_line();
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
        spawn_local(async move {
            // Asked for all at once; waited for one after the other.
            let jobs: Vec<_> = wanted
                .iter()
                .map(|p| match &p.given {
                    Some(PackRef::Inline(v)) => Ok(v.to_string()),
                    Some(PackRef::Url(u)) => Err(fetch(u.clone())),
                    None => Err(fetch(format!("{}{}.json{}", folder("packs/"), p.name, version()))),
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
                        packs.insert(p.name.clone(), t.into());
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

    // ------------------------------------------------------------ messages

    fn post(self: &Rc<Self>, msgs: Vec<Root<A::Msg>>) {
        if self.dead.get() {
            return;
        }
        for m in msgs {
            let out = self.engine.borrow_mut().send(m, js::now());
            self.take(out);
        }
        self.schedule();
        if !self.save_due.replace(true) {
            let me = self.clone();
            js::later(250.0, move || {
                me.save_due.set(false);
                me.engine.borrow_mut().save();
            });
        }
    }

    fn sender<E: 'static>(self: &Rc<Self>, on: Rc<dyn Fn(E) -> Option<Root<A::Msg>>>) -> Rc<dyn Fn(E)> {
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

    fn take(self: &Rc<Self>, out: Vec<Out<Root<A::Msg>>>) {
        let slug = A::META.slug;
        for o in out {
            match o {
                Out::Ready => emit(&self.host, "applet:ready", &json!({"applet": slug, "version": env!("CARGO_PKG_VERSION")})),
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

    fn effect(self: &Rc<Self>, e: Effect<Root<A::Msg>>) {
        let online = self.engine.borrow().online;
        match e {
            Effect::Result(r) => emit(&self.host, "applet:result", &serde_json::to_value(r).unwrap_or(Value::Null)),
            Effect::Complete(v) => {
                let mut d = json!({
                    "applet": A::META.slug,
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
                // A recording named without a whole address is a file in packs/.
                let packs = folder("packs/");
                for c in &mut what.clips {
                    if let Ok(u) = w::Url::new_with_base(&c.url, &packs) {
                        c.url = u.href();
                    }
                }
                self.speaker.play(what, self.sender(on))
            }
            Effect::PlayBack { what, on } => self.speaker.play_back(what, self.sender(on)),
            Effect::Hush => self.speaker.hush(),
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
                spawn_local(async move {
                    let r = match (url.strip_prefix("pack:"), body) {
                        (Some(p), _) => fetch(format!("{}{p}{}", folder("packs/"), version())).await.map_err(|e| Fault::pack(p, e)),
                        (None, b) => send(&url, b).await.map_err(|e| Fault::new(ErrorCode::NetworkNeeded, e)),
                    };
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
            Effect::Print => {
                let me = self.clone();
                // After the next frame, so that the sheet on the page is the current one.
                js::later(60.0, move || {
                    let _ = &me;
                    let _ = js::win().print();
                });
            }
            Effect::Download { name, mime, bytes } => download(&name, mime, &bytes),
            Effect::Tell => {
                let init = w::CustomEventInit::new();
                init.set_detail(&self.host);
                if let Ok(e) = w::CustomEvent::new_with_event_init_dict("tsumugu:store", &init) {
                    let _ = js::win().dispatch_event(&e);
                }
            }
            e @ (Effect::Fx(_) | Effect::Web(_)) => self.after.borrow_mut().push(e),
            // The engine keeps these to itself.
            Effect::Report(_) | Effect::Fail(_) | Effect::Announce(_) => {}
        }
    }

    /// Stops sound, recording, the camera and all timers.
    fn quiet(&self) {
        self.speaker.hush();
        self.recorder.close();
        self.ear.stop();
        self.eye.close();
        for (_, t) in self.timers.borrow_mut().drain() {
            js::win().clear_timeout_with_handle(t);
        }
    }

    /// The element is gone for good: lets go of everything that would keep it alive.
    fn close(&self) {
        self.listeners.borrow_mut().clear();
        if let Some((o, _)) = self.observer.borrow_mut().take() {
            o.disconnect();
        }
        self.start_no.set(self.start_no.get() + 1);
    }

    // ------------------------------------------------------------ drawing the screen

    fn schedule(&self) {
        if !self.dead.get()
            && !self.frame_due.replace(true)
            && let Some(f) = &*self.frame_fn.borrow()
        {
            let _ = js::win().request_animation_frame(f.as_ref().unchecked_ref());
        }
    }

    fn frame(self: &Rc<Self>, _t: f64) {
        self.frame_due.set(false);
        if self.dead.get() {
            return;
        }
        let now = js::now();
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
            let mut p =
                Patch { doc: &doc, composing: self.composing.get(), changed: false, still: engine.still, dropped: self.dropped.take() };
            self.busy.set(true);
            let before = dom.node.clone();
            p.patch(&tree, &new, &mut dom);
            debug_assert!(before == dom.node, "the frame around the applet is always the same element");
            self.busy.set(false);
            *tree = new;
            if self.pal_old.replace(false) {
                *self.pal.borrow_mut() = Palette::read(&self.mount);
                dom.surfaces(&mut |s| s.stale = true);
            }
            let pal = self.pal.borrow();
            dom.surfaces(&mut |s| s.paint(&pal));
            mirror(&self.host, "data-state", engine.state());
            mirror(&self.host, "data-theme", theme_name(engine.shell.theme()));
            p.changed
        };
        self.eye.attach(&self.root);
        self.place_focus(active);
        for e in self.after.take() {
            match e {
                Effect::Fx(f) => {
                    self.fx_no.set(self.fx_no.get().wrapping_add(1));
                    fx::show(&f, &self.root, &self.layer, self.fx_no.get());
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

    fn place_focus(&self, before: Option<w::Element>) {
        let focus = |e: &w::Element| {
            let _ = e.unchecked_ref::<w::HtmlElement>().focus();
        };
        // Taken out first: moving the focus sends events, which may ask for another focus.
        let wanted = self.focus.borrow_mut().take();
        if let Some(e) = wanted.and_then(|id| self.root.get_element_by_id(&id)) {
            focus(&e);
            return;
        }
        // The focused control is gone or switched off: keep the keyboard inside the applet.
        let lost = before.is_some_and(|b| !b.is_connected() || b.has_attribute("disabled"));
        if lost {
            let next = self.root.query_selector("[data-layer] [data-focus], [data-focus], #ts-stage").ok().flatten();
            if let Some(e) = next {
                focus(&e);
            }
        }
    }

    // ------------------------------------------------------------ events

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
            // Space picked the tile up when the key went down, so it must not press it as well.
            let on_tile = e.target().and_then(|t| t.dyn_into::<w::Element>().ok()).is_some_and(|t| t.has_attribute("data-drag"));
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
        on(m, "pointerover", |me, e| me.on_hover(e.unchecked_ref(), On::Enter));
        on(m, "pointerout", |me, e| me.on_hover(e.unchecked_ref(), On::Leave));
        on(m, "focusin", |me, e| {
            if let Some(t) = e.target().and_then(|t| t.dyn_into::<w::Element>().ok()) {
                one_stop(&t);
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
                me.engine.borrow_mut().online = js::win().navigator().on_line();
                me.schedule();
            });
        }
        on(&win, "pagehide", |me, _| {
            me.engine.borrow_mut().save();
        });
        on(&doc, "visibilitychange", |me, _| {
            if js::doc().visibility_state() == w::VisibilityState::Hidden {
                me.engine.borrow_mut().save();
            } else {
                me.schedule();
            }
        });
        // Pointer moves during a drag also count outside the applet.
        on(&win, "pointermove", |me, e| me.drag_move(e.unchecked_ref()));
        on(&win, "pointerup", |me, e| me.drag_end(e.unchecked_ref(), true));
        on(&win, "pointercancel", |me, e| me.drag_end(e.unchecked_ref(), false));
        on(&win, "message", |me, e| me.on_message(&e));
        on(&doc, "keydown", |me, e| {
            // On its own page the applet takes keys even when nothing in it has the focus.
            let at_page =
                e.target().is_some_and(|t| t.dyn_ref::<w::Element>().is_some_and(|t| matches!(t.tag_name().as_str(), "BODY" | "HTML")));
            if at_page && me.host.has_attribute("standalone") {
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

    /// A configuration sent by the page that holds this one in a frame.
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

    /// Finds out what an event means and acts on it. True when it meant something.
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
        }
        self.post(msgs);
        true
    }

    fn rect(&self, el: &w::Element) -> Rect {
        let (r, o) = (el.get_bounding_client_rect(), self.mount.get_bounding_client_rect());
        Rect { x: (r.left() - o.left()) as f32, y: (r.top() - o.top()) as f32, w: r.width() as f32, h: r.height() as f32 }
    }
    fn room(&self) -> (f32, f32) {
        (self.mount.client_width() as f32, self.mount.client_height() as f32)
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

    fn on_key(self: &Rc<Self>, e: &w::KeyboardEvent, at: Option<w::Element>) {
        // An input method is still putting a character together.
        if e.is_composing() || e.key_code() == 229 {
            return;
        }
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
        // Words in a text are buttons by role only, so the browser does not press them.
        let pressed = (ev.key == "Enter" || ev.key == " ") && !ev.command;
        if pressed && target.get_attribute("role").as_deref() == Some("button") && target.tag_name() != "BUTTON" {
            let ev = Event { rect: self.rect(&target), room: self.room(), ..Event::default() };
            self.fire(&path, On::Click, &ev, e.time_stamp());
            e.prevent_default();
        }
    }

    /// Arrow keys move between the words of a text, or between the controls of a group.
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
        // Only when the pointer crosses the edge of the element that asked.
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
            // Keeps the browser from selecting text or dragging an image while drawing.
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
        // The browser joins several positions into one event; all of them are wanted here.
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

    /// Width and height of an element in its own units: a canvas's logical size, an SVG's
    /// view box, or pixels.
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

/// The words or controls that stand in one `data-roving` group with this element.
fn group(at: &w::Element) -> Option<w::NodeList> {
    let all = at.closest("[data-roving]").ok()??;
    let kind = if at.has_attribute("data-word") {
        "[data-word]"
    } else {
        "button:not(:disabled), a[href], [role=button], [role=option], [role=radio]"
    };
    all.query_selector_all(kind).ok().filter(|_| at.matches(kind).unwrap_or(false))
}

/// The Tab key stops once in a group: at the control that had the focus last.
fn one_stop(at: &w::Element) {
    let Some(list) = group(at) else { return };
    for i in 0..list.length() {
        if let Some(e) = list.get(i).and_then(|n| n.dyn_into::<w::Element>().ok()) {
            let _ = e.set_attribute("tabindex", if e == *at { "0" } else { "-1" });
        }
    }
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

fn mirror(el: &w::HtmlElement, name: &str, v: &str) {
    if el.get_attribute(name).as_deref() != Some(v) {
        let _ = el.set_attribute(name, v);
    }
}

/// Puts style text into a shadow root without an inline `<style>`, which strict pages forbid.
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

/// Reads a file of this site. Tries twice, because phones lose the connection for a moment.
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

/// Reads a large file, first from the browser's own store, else from this site.
async fn file(url: &str, tell: &Rc<dyn Fn(Loaded)>) -> Result<Vec<u8>, String> {
    let bytes = async |r: &JsValue| -> Option<Vec<u8>> {
        let b = JsFuture::from(js::call(r, "arrayBuffer", &[])?.dyn_into::<js_sys::Promise>().ok()?).await.ok()?;
        Some(js_sys::Uint8Array::new(&b).to_vec())
    };
    let promise = async |v: Option<JsValue>| JsFuture::from(v?.dyn_into::<js_sys::Promise>().ok()?).await.ok();
    // Absent on pages without https; the browser's normal cache is then the only one.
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
