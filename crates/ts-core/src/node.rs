use crate::draw::{Canvas, Draw};
use std::borrow::Cow;
use std::rc::Rc;

pub type Str = Cow<'static, str>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum On {
    Click,

    Input,

    Change,
    Key,
    Down,
    Move,
    Up,

    Cancel,
    Focus,
    Blur,
    Enter,
    Leave,

    Drop,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerKind {
    #[default]
    Mouse,
    Touch,
    Pen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub x: f32,
    pub y: f32,

    pub t: f64,

    pub pressure: f32,
}

impl Sample {
    pub fn pt(&self) -> [f32; 2] {
        [self.x, self.y]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub key: String,

    pub code: String,
    pub shift: bool,

    pub command: bool,
    pub repeat: bool,
    pub value: String,
    pub checked: bool,
    pub pointer: i32,
    pub kind: PointerKind,

    pub at: Vec<Sample>,
    pub payload: String,

    pub index: usize,

    pub rect: Rect,

    pub room: (f32, f32),
}

impl Event {
    pub fn last(&self) -> Sample {
        self.at.last().copied().unwrap_or_default()
    }
}

type Call<M> = Rc<dyn Fn(&Event) -> Option<M>>;

pub enum Handler<M> {
    Msg(M),
    Call(Call<M>),
}

impl<M: Clone> Clone for Handler<M> {
    fn clone(&self) -> Self {
        match self {
            Handler::Msg(m) => Handler::Msg(m.clone()),
            Handler::Call(f) => Handler::Call(f.clone()),
        }
    }
}

impl<M: Clone> Handler<M> {
    pub fn run(&self, e: &Event) -> Option<M> {
        match self {
            Handler::Msg(m) => Some(m.clone()),
            Handler::Call(f) => f(e),
        }
    }
}

pub enum Node<M> {
    Empty,
    Text(Str),
    El(Box<El<M>>),
}

pub struct El<M> {
    pub tag: &'static str,
    pub svg: bool,
    pub key: Option<Str>,

    pub attrs: Vec<(&'static str, Str)>,
    pub class: String,
    pub style: String,

    pub value: Option<Str>,
    pub checked: Option<bool>,
    pub on: Vec<(On, Handler<M>)>,
    pub kids: Vec<Node<M>>,
    pub canvas: Option<Canvas>,

    pub markup: Option<Rc<str>>,
}

pub fn el<M>(tag: &'static str) -> Node<M> {
    Node::El(Box::new(El {
        tag,
        svg: false,
        key: None,
        attrs: Vec::new(),
        class: String::new(),
        style: String::new(),
        value: None,
        checked: None,
        on: Vec::new(),
        kids: Vec::new(),
        canvas: None,
        markup: None,
    }))
}

pub fn sv<M>(tag: &'static str) -> Node<M> {
    let mut n = el(tag);
    if let Node::El(e) = &mut n {
        e.svg = true;
    }
    n
}

pub fn svg<M>(w: f32, h: f32) -> Node<M> {
    sv("svg").attr("viewBox", format!("0 0 {w} {h}"))
}

pub fn text<M>(s: impl Into<Str>) -> Node<M> {
    Node::Text(s.into())
}

pub fn empty<M>() -> Node<M> {
    Node::Empty
}

pub fn when<M>(yes: bool, f: impl FnOnce() -> Node<M>) -> Node<M> {
    if yes { f() } else { Node::Empty }
}

macro_rules! tags {
    ($($name:ident)*) => { $(pub fn $name<M>() -> Node<M> { el(stringify!($name)) })* };
}
tags!(div span section header footer main nav ul ol li table thead tbody tr th td label form fieldset legend details summary figure);

macro_rules! text_tags {
    ($($name:ident)*) => { $(pub fn $name<M>(s: impl Into<Str>) -> Node<M> { el(stringify!($name)).text(s) })* };
}
text_tags!(h1 h2 h3 p small strong em);

pub fn btn<M>(label: impl Into<Str>) -> Node<M> {
    el("button").attr("type", "button").text(label)
}

pub fn button<M>() -> Node<M> {
    el("button").attr("type", "button")
}

pub fn field<M>(label: impl Into<Str>, value: impl Into<Str>) -> Node<M> {
    el("input")
        .attr("type", "text")
        .attr("autocomplete", "off")
        .attr("autocapitalize", "off")
        .attr("autocorrect", "off")
        .attr("spellcheck", "false")
        .aria(label)
        .value(value)
}

pub fn area<M>(label: impl Into<Str>, value: impl Into<Str>) -> Node<M> {
    el("textarea").attr("rows", "3").attr("spellcheck", "false").aria(label).value(value)
}

pub fn link<M>(label: impl Into<Str>, href: impl Into<Str>) -> Node<M> {
    el("a").attr("href", href).attr("target", "_blank").attr("rel", "noopener noreferrer").text(label)
}

pub fn canvas<M>(w: f32, h: f32, ops: Vec<Draw>) -> Node<M> {
    let mut n = el("canvas").attr("role", "img");
    if let Node::El(e) = &mut n {
        e.canvas = Some(Canvas { w, h, ops: Rc::new(ops) });
    }
    n
}

pub fn picture<M>(markup: impl Into<Rc<str>>, alt: impl Into<Str>) -> Node<M> {
    let alt = alt.into();
    let mut n = el("span").class("pic");
    if let Node::El(e) = &mut n {
        e.markup = Some(markup.into());
    }
    if alt.is_empty() { n.hidden_from_readers() } else { n.attr("role", "img").aria(alt) }
}

impl<M> Node<M> {
    pub fn el(&self) -> Option<&El<M>> {
        match self {
            Node::El(e) => Some(e),
            _ => None,
        }
    }
    fn with(mut self, f: impl FnOnce(&mut El<M>)) -> Self {
        if let Node::El(e) = &mut self {
            f(e);
        }
        self
    }

    pub fn attr(self, name: &'static str, v: impl Into<Str>) -> Self {
        let v = v.into();
        self.with(|e| match name {
            "class" => push_class(&mut e.class, &v),
            "style" => push_style(&mut e.style, &v),
            _ => match e.attrs.iter_mut().find(|(n, _)| *n == name) {
                Some(a) => a.1 = v,
                None => e.attrs.push((name, v)),
            },
        })
    }
    pub fn attr_if(self, yes: bool, name: &'static str, v: impl Into<Str>) -> Self {
        if yes { self.attr(name, v) } else { self }
    }
    pub fn id(self, v: impl Into<Str>) -> Self {
        self.attr("id", v)
    }

    pub fn class(self, v: &str) -> Self {
        self.with(|e| push_class(&mut e.class, v))
    }
    pub fn class_if(self, yes: bool, v: &str) -> Self {
        if yes { self.class(v) } else { self }
    }

    pub fn style(self, v: impl AsRef<str>) -> Self {
        self.with(|e| push_style(&mut e.style, v.as_ref()))
    }

    pub fn key(self, k: impl Into<Str>) -> Self {
        self.with(|e| e.key = Some(k.into()))
    }

    pub fn aria(self, v: impl Into<Str>) -> Self {
        self.attr("aria-label", v)
    }
    pub fn role(self, v: impl Into<Str>) -> Self {
        self.attr("role", v)
    }
    pub fn hidden_from_readers(self) -> Self {
        self.attr("aria-hidden", "true")
    }

    pub fn zh(self) -> Self {
        self.attr("lang", "zh-Hant-TW").class("zh")
    }

    pub fn disabled(self, yes: bool) -> Self {
        if yes { self.attr("disabled", "") } else { self }
    }

    pub fn pressed(self, yes: bool) -> Self {
        self.attr("aria-pressed", if yes { "true" } else { "false" })
    }
    pub fn value(self, v: impl Into<Str>) -> Self {
        self.with(|e| e.value = Some(v.into()))
    }
    pub fn checked(self, v: bool) -> Self {
        self.with(|e| e.checked = Some(v))
    }

    pub fn focus_here(self) -> Self {
        self.attr("data-focus", "")
    }
    pub fn text(self, s: impl Into<Str>) -> Self {
        self.with(|e| e.kids.push(Node::Text(s.into())))
    }
    pub fn kid(self, n: Node<M>) -> Self {
        self.with(|e| e.kids.push(n))
    }
    pub fn kids(self, n: impl IntoIterator<Item = Node<M>>) -> Self {
        self.with(|e| e.kids.extend(n))
    }

    pub fn on_click(self, m: M) -> Self {
        self.with(|e| e.on.push((On::Click, Handler::Msg(m))))
    }
    pub fn on(self, kind: On, f: impl Fn(&Event) -> Option<M> + 'static) -> Self {
        self.with(|e| e.on.push((kind, Handler::Call(Rc::new(f)))))
    }

    pub fn on_input(self, f: impl Fn(String) -> M + 'static) -> Self {
        self.on(On::Input, move |e| Some(f(e.value.clone())))
    }

    pub fn on_key(self, f: impl Fn(&Event) -> Option<M> + 'static) -> Self {
        self.on(On::Key, move |e| if e.command { None } else { f(e) })
    }

    pub fn code(self, codes: impl Into<Str>) -> Self {
        self.attr("data-code", codes)
    }

    pub fn hotkey(self, key: impl Into<Str>) -> Self {
        self.attr("data-hotkey", key)
    }

    pub fn drag(self, payload: impl Into<Str>) -> Self {
        self.attr("data-drag", payload)
    }

    pub fn zone(self, id: impl Into<Str>, f: impl Fn(&Event) -> Option<M> + 'static) -> Self {
        self.attr("data-zone", id).on(On::Drop, f)
    }
}

impl<M: 'static> Node<M> {
    pub fn map<N: 'static>(self, f: impl Fn(M) -> N + 'static) -> Node<N> {
        self.map_rc(&(Rc::new(f) as Rc<dyn Fn(M) -> N>))
    }
    fn map_rc<N: 'static>(self, f: &Rc<dyn Fn(M) -> N>) -> Node<N> {
        match self {
            Node::Empty => Node::Empty,
            Node::Text(s) => Node::Text(s),
            Node::El(e) => {
                let e = *e;
                Node::El(Box::new(El {
                    tag: e.tag,
                    svg: e.svg,
                    key: e.key,
                    attrs: e.attrs,
                    class: e.class,
                    style: e.style,
                    value: e.value,
                    checked: e.checked,
                    on: e
                        .on
                        .into_iter()
                        .map(|(k, h)| {
                            let h = match h {
                                Handler::Msg(m) => Handler::Msg(f(m)),
                                Handler::Call(g) => {
                                    let f = f.clone();
                                    Handler::Call(Rc::new(move |ev: &Event| g(ev).map(|m| f(m))) as Call<N>)
                                }
                            };
                            (k, h)
                        })
                        .collect(),
                    kids: e.kids.into_iter().map(|k| k.map_rc(f)).collect(),
                    canvas: e.canvas,
                    markup: e.markup,
                }))
            }
        }
    }
}

impl<M> El<M> {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| *n == name).map(|(_, v)| v.as_ref())
    }
    pub fn handler(&self, kind: On) -> Option<&Handler<M>> {
        self.on.iter().find(|(k, _)| *k == kind).map(|(_, h)| h)
    }
    pub fn is_disabled(&self) -> bool {
        self.get("disabled").is_some()
    }

    pub fn is_text_field(&self) -> bool {
        self.tag == "textarea"
            || (self.tag == "input" && !matches!(self.get("type"), Some("checkbox" | "radio" | "range" | "button" | "file")))
    }

    pub fn takes_enter(&self) -> bool {
        let slider = self.tag == "input" && self.get("type") == Some("range");
        self.is_pressable() && !slider || self.get("role") == Some("button")
    }

    pub fn is_pressable(&self) -> bool {
        matches!(self.tag, "button" | "a" | "summary") || (self.tag == "input" && !self.is_text_field()) || self.tag == "select"
    }
}

fn push_class(c: &mut String, v: &str) {
    for w in v.split_whitespace() {
        if !c.split(' ').any(|x| x == w) {
            if !c.is_empty() {
                c.push(' ');
            }
            c.push_str(w);
        }
    }
}

fn push_style(c: &mut String, v: &str) {
    let v = v.trim().trim_end_matches(';');
    if v.is_empty() {
        return;
    }
    if !c.is_empty() {
        c.push(';');
    }
    c.push_str(v);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_do_not_repeat_and_attributes_replace() {
        let n: Node<()> = div().class("a b").class("b c").attr("x", "1").attr("x", "2").style("top:0;").style("left:1px");
        let e = n.el().unwrap();
        assert_eq!(e.class, "a b c");
        assert_eq!(e.get("x"), Some("2"));
        assert_eq!(e.style, "top:0;left:1px");
    }

    #[test]
    fn map_wraps_messages() {
        #[derive(Clone, Debug, PartialEq)]
        enum Outer {
            In(u8),
        }
        let n = div().kid(btn("x").on_click(3u8)).kid(field("f", "").on_input(|s| s.len() as u8)).map(Outer::In);
        let kids = &n.el().unwrap().kids;
        let ev = Event { value: "abcd".into(), ..Event::default() };
        assert_eq!(kids[0].el().unwrap().handler(On::Click).unwrap().run(&ev), Some(Outer::In(3)));
        assert_eq!(kids[1].el().unwrap().handler(On::Input).unwrap().run(&ev), Some(Outer::In(4)));
    }

    #[test]
    fn field_kinds() {
        assert!(field::<()>("a", "").el().unwrap().is_text_field());
        assert!(btn::<()>("a").el().unwrap().is_pressable());
        assert!(!el::<()>("input").attr("type", "range").el().unwrap().is_text_field());
    }
}
