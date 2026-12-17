//! Defines the custom element `<tsumugu-applet-…>` from Rust.
//!
//! A custom element needs a class that extends `HTMLElement`, and wasm-bindgen cannot
//! export one. A `Proxy` around a bound copy of `HTMLElement` is a constructor too: its
//! `construct` trap makes a real element, and traps on its methods receive `this`.

use super::js;
use js_sys::{Array, Function, Object, Proxy, Reflect};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use web_sys as w;

/// One element on the page, whatever applet it runs.
pub trait Instance {
    fn set_config(&self, v: JsValue);
    fn config(&self) -> JsValue;
    /// The element left the page.
    fn suspend(&self);
    /// The element came back.
    fn resume(&self);
    fn host(&self) -> w::HtmlElement;
}

thread_local! {
    static ALL: RefCell<HashMap<u32, Rc<dyn Instance>>> = RefCell::default();
    static NEXT: RefCell<u32> = const { RefCell::new(0) };
}

const MARK: &str = "__tsumugu";

fn of(el: &JsValue) -> Option<Rc<dyn Instance>> {
    let id = js::get(el, MARK).as_f64()? as u32;
    ALL.with_borrow(|m| m.get(&id).cloned())
}

/// Elements of this module that are on the page now.
pub fn hosts() -> Vec<w::HtmlElement> {
    ALL.try_with(|a| a.try_borrow().map(|m| m.values().map(|i| i.host()).collect()).unwrap_or_default()).unwrap_or_default()
}

fn callable(base: &Function, f: impl FnMut(JsValue, Array) -> JsValue + 'static) -> JsValue {
    let mut f = f;
    let trap = Closure::<dyn FnMut(JsValue, JsValue, Array) -> JsValue>::new(move |_target, this, args| f(this, args));
    let handler = Object::new();
    js::set(&handler, "apply", &trap.into_js_value());
    Proxy::new(base, &handler).into()
}

pub fn define(tag: &str, make: impl Fn(w::HtmlElement, JsValue) -> Rc<dyn Instance> + 'static) {
    let win: JsValue = js::win().into();
    let registry = js::get(&win, "customElements");
    if js::call(&registry, "get", &[tag.into()]).is_some_and(|v| !v.is_undefined()) {
        return;
    }
    let html: Function = js::get(&win, "HTMLElement").unchecked_into();
    let base: Function = js::call(&html, "bind", &[JsValue::NULL]).expect("functions can be bound").unchecked_into();

    let parent: Object = js::get(&html, "prototype").unchecked_into();
    let proto: Object = Object::create(&parent);
    js::set(
        &proto,
        "connectedCallback",
        &callable(&base, move |this, _| {
            if let Some(i) = of(&this) {
                i.resume();
                return JsValue::UNDEFINED;
            }
            // A page may have set `config` before this module was loaded.
            let own = js::has_own(&this, "config");
            let early = if own { js::get(&this, "config") } else { JsValue::UNDEFINED };
            if own {
                js::delete(&this, "config");
            }
            let id = NEXT.with_borrow_mut(|n| {
                *n += 1;
                *n
            });
            js::set(&this, MARK, &id.into());
            let i = make(this.unchecked_into(), early);
            ALL.with_borrow_mut(|m| m.insert(id, i));
            JsValue::UNDEFINED
        }),
    );
    js::set(
        &proto,
        "disconnectedCallback",
        &callable(&base, |this, _| {
            if let Some(i) = of(&this) {
                i.suspend();
            }
            js::later(0.0, move || {
                let gone = !this.unchecked_ref::<w::Node>().is_connected();
                if gone && let Some(id) = js::get(&this, MARK).as_f64() {
                    let i = ALL.with_borrow_mut(|m| m.remove(&(id as u32)));
                    js::set(&this, MARK, &JsValue::UNDEFINED);
                    drop(i);
                }
            });
            JsValue::UNDEFINED
        }),
    );
    let access = js::object(&[
        ("configurable", true.into()),
        ("enumerable", true.into()),
        ("get", callable(&base, |this, _| of(&this).map_or(JsValue::UNDEFINED, |i| i.config()))),
        (
            "set",
            callable(&base, |this, args| {
                match of(&this) {
                    Some(i) => i.set_config(args.get(0)),
                    None => {
                        // Not on the page yet: keep it on the element until it is.
                        let d = js::object(&[("configurable", true.into()), ("writable", true.into()), ("value", args.get(0))]);
                        js::define(&this, "config", &d);
                    }
                }
                JsValue::UNDEFINED
            }),
        ),
    ]);
    js::define(&proto, "config", &access);

    let trap = {
        let html = html.clone();
        Closure::<dyn FnMut(JsValue, Array, Function) -> JsValue>::new(move |_target, _args, new_target: Function| {
            Reflect::construct_with_new_target(&html, &Array::new(), &new_target).unwrap_or(JsValue::NULL)
        })
    };
    let handler = Object::new();
    js::set(&handler, "construct", &trap.into_js_value());
    let value = js::object(&[("value", proto.clone().into()), ("writable", false.into())]);
    js::define(&base, "prototype", &value);
    let class = Proxy::new(&base, &handler);
    js::set(&proto, "constructor", &class);
    if js::call(&registry, "define", &[tag.into(), class.into()]).is_none() {
        js::log_error(&format!("<{tag}> could not be defined"));
    }
}
