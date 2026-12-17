//! The screen as data. A view returns a tree of [`Node`]; the runtime changes the page
//! to match it. Nothing here touches the browser, so a test can read and click the tree.

use crate::draw::{Canvas, Draw};
use std::borrow::Cow;
use std::rc::Rc;

pub type Str = Cow<'static, str>;

/// What can happen to an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum On {
    Click,
    /// Text was typed. [`Event::value`] holds the whole text.
    Input,
    /// A checkbox, select or range was changed.
    Change,
    Key,
    Down,
    Move,
    Up,
    /// The browser took the pointer away.
    Cancel,
    Focus,
    Blur,
    Enter,
    Leave,
    /// Something was dropped on this zone. [`Event::payload`] says what.
    Drop,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerKind {
    #[default]
    Mouse,
    Touch,
    Pen,
}

/// One position of a pointer. On a canvas the units are the canvas's own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub x: f32,
    pub y: f32,
    /// Milliseconds, same clock as `Cx::now`.
    pub t: f64,
    /// 0 to 1. Only a pen reports real pressure.
    pub pressure: f32,
}

impl Sample {
    pub fn pt(&self) -> [f32; 2] {
        [self.x, self.y]
    }
}

/// A rectangle in pixels, measured from the top left of the applet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// What an event carries. Fields that do not apply are empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    /// `KeyboardEvent.key`, for example "Enter", " ", "ArrowLeft", "1".
    pub key: String,
    /// `KeyboardEvent.code`, for example "KeyQ". It names the physical key.
    pub code: String,
    pub shift: bool,
    /// Ctrl, Alt or Meta is held: normally a browser shortcut, so leave the key alone.
    pub command: bool,
    pub repeat: bool,
    pub value: String,
    pub checked: bool,
    pub pointer: i32,
    pub kind: PointerKind,
    /// Every position since the last event, oldest first. At least one for pointer events.
    pub at: Vec<Sample>,
    pub payload: String,
    /// For a drop on a list: how many items lie before the drop position.
    pub index: usize,
    /// Where the element is.
    pub rect: Rect,
    /// Size of the applet on the page.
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

/// Anything on the screen.
pub enum Node<M> {
    /// Nothing. It keeps its place among its siblings.
    Empty,
    Text(Str),
    El(Box<El<M>>),
}

pub struct El<M> {
    pub tag: &'static str,
    pub svg: bool,
    pub key: Option<Str>,
    /// Attributes in the order given. `class` and `style` are kept apart.
    pub attrs: Vec<(&'static str, Str)>,
    pub class: String,
    pub style: String,
    /// The text of an input, or the choice of a select.
    pub value: Option<Str>,
    pub checked: Option<bool>,
    pub on: Vec<(On, Handler<M>)>,
    pub kids: Vec<Node<M>>,
    pub canvas: Option<Canvas>,
    /// Markup of a drawing from the picture pack, set as it is.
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

/// An SVG element such as `g`, `path`, `circle`, `line`, `text`.
pub fn sv<M>(tag: &'static str) -> Node<M> {
    let mut n = el(tag);
    if let Node::El(e) = &mut n {
        e.svg = true;
    }
    n
}

/// An `<svg>` with a view box. It needs `.aria("…")` or `.hidden_from_readers()`.
pub fn svg<M>(w: f32, h: f32) -> Node<M> {
    sv("svg").attr("viewBox", format!("0 0 {w} {h}"))
}

pub fn text<M>(s: impl Into<Str>) -> Node<M> {
    Node::Text(s.into())
}

pub fn empty<M>() -> Node<M> {
    Node::Empty
}

/// The node when `yes`, otherwise nothing.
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

/// A button with visible text. Use `.aria("…")` when the text alone is not a clear name.
pub fn btn<M>(label: impl Into<Str>) -> Node<M> {
    el("button").attr("type", "button").text(label)
}

/// A button without text of its own. Give it children, or an `aria` name.
pub fn button<M>() -> Node<M> {
    el("button").attr("type", "button")
}

/// A one-line text field. Its label is read out; show one beside it as well.
pub fn field<M>(label: impl Into<Str>, value: impl Into<Str>) -> Node<M> {
    el("input")
        .attr("type", "text")
        .attr("autocomplete", "off")
        .attr("autocapitalize", "off")
        .attr("spellcheck", "false")
        .aria(label)
        .value(value)
}

/// A text area with several lines.
pub fn area<M>(label: impl Into<Str>, value: impl Into<Str>) -> Node<M> {
    el("textarea").attr("rows", "3").attr("spellcheck", "false").aria(label).value(value)
}

/// A link that opens in a new tab.
pub fn link<M>(label: impl Into<Str>, href: impl Into<Str>) -> Node<M> {
    el("a").attr("href", href).attr("target", "_blank").attr("rel", "noopener noreferrer").text(label)
}

/// A canvas `w` by `h` units. Give it `.aria("…")`, and keep a control in the page for
/// everything a learner can do on it.
pub fn canvas<M>(w: f32, h: f32, ops: Vec<Draw>) -> Node<M> {
    let mut n = el("canvas").attr("role", "img");
    if let Node::El(e) = &mut n {
        e.canvas = Some(Canvas { w, h, ops: Rc::new(ops) });
    }
    n
}

/// A drawing from the picture pack. `alt` is read out; pass "" when it only decorates.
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
    /// Sets an attribute. Setting it again replaces it.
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
    /// Adds one or more class names.
    pub fn class(self, v: &str) -> Self {
        self.with(|e| push_class(&mut e.class, v))
    }
    pub fn class_if(self, yes: bool, v: &str) -> Self {
        if yes { self.class(v) } else { self }
    }
    /// Adds inline style, for example `"left:12px"`.
    pub fn style(self, v: impl AsRef<str>) -> Self {
        self.with(|e| push_style(&mut e.style, v.as_ref()))
    }
    /// Ties the node to an item, so it keeps its element when a list is reordered.
    pub fn key(self, k: impl Into<Str>) -> Self {
        self.with(|e| e.key = Some(k.into()))
    }
    /// The name a screen reader speaks.
    pub fn aria(self, v: impl Into<Str>) -> Self {
        self.attr("aria-label", v)
    }
    pub fn role(self, v: impl Into<Str>) -> Self {
        self.attr("role", v)
    }
    pub fn hidden_from_readers(self) -> Self {
        self.attr("aria-hidden", "true")
    }
    /// Marks Traditional Chinese text, so it gets the right font and voice.
    pub fn zh(self) -> Self {
        self.attr("lang", "zh-Hant-TW").class("zh")
    }
    /// A disabled control stays readable but does nothing.
    pub fn disabled(self, yes: bool) -> Self {
        if yes { self.attr("disabled", "") } else { self }
    }
    /// For a toggle button or a chosen option.
    pub fn pressed(self, yes: bool) -> Self {
        self.attr("aria-pressed", if yes { "true" } else { "false" })
    }
    pub fn value(self, v: impl Into<Str>) -> Self {
        self.with(|e| e.value = Some(v.into()))
    }
    pub fn checked(self, v: bool) -> Self {
        self.with(|e| e.checked = Some(v))
    }
    /// Takes the keyboard focus when the focused element disappears from the screen.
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
    /// Sends `m` when clicked, tapped, or activated with Enter or Space.
    pub fn on_click(self, m: M) -> Self {
        self.with(|e| e.on.push((On::Click, Handler::Msg(m))))
    }
    pub fn on(self, kind: On, f: impl Fn(&Event) -> Option<M> + 'static) -> Self {
        self.with(|e| e.on.push((kind, Handler::Call(Rc::new(f)))))
    }
    /// Sends the whole text each time it changes.
    pub fn on_input(self, f: impl Fn(String) -> M + 'static) -> Self {
        self.on(On::Input, move |e| Some(f(e.value.clone())))
    }
    /// Keys pressed on this element or inside it. Return `None` for keys you do not use.
    /// Enter and Space on a button inside are not passed up, because they press that button.
    /// Keys typed in a text field are not passed up either, except Escape.
    pub fn on_key(self, f: impl Fn(&Event) -> Option<M> + 'static) -> Self {
        self.on(On::Key, move |e| if e.command { None } else { f(e) })
    }
    /// The key that presses this control from anywhere in the applet, for example `"1"`,
    /// `"Enter"` or `" "`. It does not fire while the learner types in a field, except Enter
    /// in a one-line field.
    pub fn hotkey(self, key: impl Into<Str>) -> Self {
        self.attr("data-hotkey", key)
    }
    /// Makes this element draggable. `payload` names it to the zone it is dropped on.
    /// It can also be picked with a tap, Enter or Space and placed on a zone the same way.
    pub fn drag(self, payload: impl Into<Str>) -> Self {
        self.attr("data-drag", payload)
    }
    /// Makes this element a place where draggables can be dropped.
    pub fn zone(self, id: impl Into<Str>, f: impl Fn(&Event) -> Option<M> + 'static) -> Self {
        self.attr("data-zone", id).on(On::Drop, f)
    }
}

impl<M: 'static> Node<M> {
    /// Wraps every message. Use it to place a part with its own message type.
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
    /// A field the learner types in.
    pub fn is_text_field(&self) -> bool {
        self.tag == "textarea"
            || (self.tag == "input" && !matches!(self.get("type"), Some("checkbox" | "radio" | "range" | "button" | "file")))
    }
    /// Enter or Space activates it.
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
