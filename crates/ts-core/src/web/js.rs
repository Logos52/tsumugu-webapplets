use js_sys::{Array, Function, JSON, Object, Promise, Reflect};
use wasm_bindgen::prelude::*;
use web_sys as w;

pub fn win() -> w::Window {
    w::window().expect("applets run in a page")
}
pub fn doc() -> w::Document {
    win().document().expect("applets run in a page")
}

pub fn height() -> f64 {
    doc().document_element().map_or(0.0, |e| f64::from(e.client_height()))
}

#[wasm_bindgen]
extern "C" {
    type ImportMeta;
    #[wasm_bindgen(method, getter)]
    fn url(this: &ImportMeta) -> String;
    #[wasm_bindgen(thread_local_v2, js_namespace = import, js_name = meta)]
    static META: ImportMeta;

    #[wasm_bindgen(js_namespace = console, js_name = error)]
    pub fn log_error(s: &str);
}

pub fn module_url() -> String {
    META.with(|m| m.url())
}

pub fn now() -> f64 {
    thread_local!(static ORIGIN: f64 = {
        let p = win().performance().expect("every browser has it");
        js_sys::Date::now() - p.now()
    });
    ORIGIN.with(|o| o + win().performance().map_or(0.0, |p| p.now()))
}

pub fn stamp(t: f64) -> f64 {
    now() - win().performance().map_or(0.0, |p| p.now()) + t
}

pub fn get(o: &JsValue, key: &str) -> JsValue {
    Reflect::get(o, &key.into()).unwrap_or(JsValue::UNDEFINED)
}
pub fn set(o: &JsValue, key: &str, v: &JsValue) {
    let _ = Reflect::set(o, &key.into(), v);
}

pub fn has_own(o: &JsValue, key: &str) -> bool {
    Object::has_own(o.unchecked_ref::<Object>(), &key.into())
}
pub fn delete(o: &JsValue, key: &str) {
    let _ = Reflect::delete_property(o.unchecked_ref::<Object>(), &key.into());
}

pub fn define(o: &JsValue, key: &str, descriptor: &JsValue) {
    let _ = Reflect::define_property(o.unchecked_ref::<Object>(), &key.into(), descriptor.unchecked_ref::<Object>());
}

pub fn call(o: &JsValue, name: &str, args: &[JsValue]) -> Option<JsValue> {
    let f: Function = get(o, name).dyn_into().ok()?;
    f.apply(o, &args.iter().collect::<Array>()).ok()
}
pub fn parse(json: &str) -> JsValue {
    JSON::parse(json).unwrap_or(JsValue::NULL)
}
pub fn object(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        set(&o, k, v);
    }
    o.into()
}
pub fn message(e: &JsValue) -> String {
    let m = get(e, "message");
    m.as_string().or_else(|| e.as_string()).unwrap_or_else(|| "unknown reason".into())
}

pub fn animate(el: &w::Element, frames: &str, options: &str) {
    call(el, "animate", &[parse(frames), parse(options)]);
}

fn animations(el: &w::Element, id: &str) -> Vec<JsValue> {
    let all = call(el, "getAnimations", &[]).and_then(|a| a.dyn_into::<Array>().ok()).unwrap_or_default();
    all.iter().filter(|a| get(a, "id") == id).collect()
}

pub fn is_flying(el: &w::Element) -> bool {
    !animations(el, "fly").is_empty()
}

pub fn stop_sliding(el: &w::Element) {
    for a in animations(el, "slide").iter().chain(&animations(el, "fly")) {
        call(a, "cancel", &[]);
    }
}

pub fn sleep(ms: f64) -> Promise {
    Promise::new(&mut |done, _| {
        let _ = win().set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms as i32);
    })
}

pub fn next_frame(f: impl FnOnce() + 'static) {
    let _ = win().request_animation_frame(Closure::once_into_js(f).unchecked_ref());
}

pub fn after_the_next_frame(f: impl FnOnce() + 'static) {
    let c = Closure::once_into_js(move || {
        later(0.0, f);
    });
    let _ = win().request_animation_frame(c.unchecked_ref());
}

pub fn measured(name: &str, f: impl FnOnce()) {
    let Some(p) = win().performance() else { return f() };
    let start = p.now();
    f();
    call(&p, "measure", &[name.into(), object(&[("start", start.into()), ("end", p.now().into())])]);
}

pub fn noted(name: &str, from: f64) {
    if let Some(p) = win().performance() {
        call(&p, "measure", &[name.into(), object(&[("start", from.into()), ("end", p.now().into())])]);
    }
}

pub fn later(ms: f64, f: impl FnOnce() + 'static) -> i32 {
    let c = Closure::once_into_js(f);
    win().set_timeout_with_callback_and_timeout_and_arguments_0(c.unchecked_ref(), ms.max(0.0) as i32).unwrap_or(0)
}

pub struct Listener {
    target: w::EventTarget,
    kind: &'static str,
    f: Closure<dyn FnMut(w::Event)>,
    capture: bool,
}

impl Listener {
    pub fn new(target: &w::EventTarget, kind: &'static str, f: impl FnMut(w::Event) + 'static) -> Listener {
        Listener::with(target, kind, false, f)
    }
    pub fn with(target: &w::EventTarget, kind: &'static str, capture: bool, f: impl FnMut(w::Event) + 'static) -> Listener {
        let f = Closure::<dyn FnMut(w::Event)>::new(f);
        let opts = object(&[("capture", capture.into()), ("passive", false.into())]);
        call(target, "addEventListener", &[kind.into(), f.as_ref().clone(), opts]);
        Listener { target: target.clone(), kind, f, capture }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback_and_bool(self.kind, self.f.as_ref().unchecked_ref(), self.capture);
    }
}
