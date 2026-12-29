use super::js;
use super::paint::Surface;
use crate::node::{El, Node, On};
use std::collections::HashMap;
use wasm_bindgen::JsCast;
use web_sys as w;

pub struct Dom {
    pub node: w::Node,
    pub kids: Vec<Dom>,
    pub surface: Option<Surface>,
}

const SVG: &str = "http://www.w3.org/2000/svg";

pub struct Spot {
    pub at: (f64, f64),
    pub open: bool,
    pub zone: Option<String>,
}

struct Moved {
    from: (f64, f64),
    el: w::Element,
    flies: bool,
}

pub type Places = HashMap<String, Spot>;

const BIG: usize = 4000;
const WAITING: &str = "tsMarkup";

fn is_big<M>(e: &El<M>) -> bool {
    e.markup.as_ref().is_some_and(|m| m.len() > BIG)
}

fn fill_late(el: &w::Element, markup: &str) {
    js::set(el, WAITING, &markup.into());
    let el = el.clone();
    js::after_the_next_frame(move || {
        if let Some(m) = js::get(&el, WAITING).as_string() {
            js::delete(&el, WAITING);
            el.set_inner_html(&m);
        }
    });
}

pub struct Patch<'a> {
    pub doc: &'a w::Document,

    pub composing: bool,
    pub changed: bool,

    pub still: bool,
}

impl Patch<'_> {
    pub fn create<M>(&mut self, n: &Node<M>) -> Dom {
        self.changed = true;
        match n {
            Node::Empty => Dom { node: self.doc.create_text_node("").into(), kids: vec![], surface: None },
            Node::Text(s) => Dom { node: self.doc.create_text_node(s).into(), kids: vec![], surface: None },
            Node::El(e) => self.create_el(e),
        }
    }

    fn create_el<M>(&mut self, e: &El<M>) -> Dom {
        let el: w::Element = if e.svg {
            self.doc.create_element_ns(Some(SVG), e.tag).expect("a fixed tag name")
        } else {
            self.doc.create_element(e.tag).expect("a fixed tag name")
        };
        if !e.class.is_empty() {
            let _ = el.set_attribute("class", &e.class);
        }
        for (k, v) in &e.attrs {
            let _ = el.set_attribute(k, v);
        }
        if !e.style.is_empty() {
            set_style(&el, &e.style);
        }
        let mut surface = None;
        if let Some(c) = &e.canvas {
            surface = Some(Surface::new(el.unchecked_ref(), c));
        }
        if e.handler(On::Down).is_some() {
            let _ = el.unchecked_ref::<w::HtmlElement>().style().set_property("touch-action", "none");
        }
        let kids = if let Some(m) = &e.markup {
            el.set_inner_html(m);
            vec![]
        } else {
            e.kids
                .iter()
                .map(|k| {
                    let d = self.create(k);
                    let _ = el.append_child(&d.node);
                    d
                })
                .collect()
        };

        if let Some(v) = &e.value {
            set_value(&el, v);
        }
        if let (Some(c), Some(i)) = (e.checked, el.dyn_ref::<w::HtmlInputElement>()) {
            i.set_checked(c);
        }
        Dom { node: el.into(), kids, surface }
    }

    pub fn patch<M>(&mut self, old: &Node<M>, new: &Node<M>, dom: &mut Dom) {
        match (old, new) {
            (Node::Empty, Node::Empty) => {}
            (Node::Text(a), Node::Text(b)) if a == b => {}
            (Node::Empty | Node::Text(_), Node::Empty | Node::Text(_)) => {
                dom.node.set_node_value(Some(if let Node::Text(s) = new { s } else { "" }));
                self.changed = true;
            }
            (Node::El(a), Node::El(b))
                if a.tag == b.tag && a.key == b.key && a.markup == b.markup && a.canvas.is_some() == b.canvas.is_some() =>
            {
                self.patch_el(a, b, dom)
            }
            (Node::El(a), Node::El(b)) if a.tag == b.tag && a.key == b.key && is_big(a) && is_big(b) => {
                self.patch_el(a, b, dom);
                if let Some(m) = &b.markup {
                    fill_late(dom.node.unchecked_ref(), m);
                }
            }
            _ => {
                let fresh = self.create(new);
                if let Some(p) = dom.node.parent_node() {
                    let _ = p.replace_child(&fresh.node, &dom.node);
                }
                *dom = fresh;
            }
        }
    }

    fn patch_el<M>(&mut self, a: &El<M>, b: &El<M>, dom: &mut Dom) {
        let el: &w::Element = dom.node.unchecked_ref();
        if a.class != b.class {
            let _ = el.set_attribute("class", &b.class);
            self.changed = true;
        }
        if a.style != b.style {
            set_style(el, &b.style);
            self.changed = true;
        }
        if a.attrs != b.attrs {
            for (k, v) in &b.attrs {
                if a.get(k) != Some(v) {
                    let _ = el.set_attribute(k, v);
                    self.changed = true;
                }
            }
            for (k, _) in &a.attrs {
                if b.get(k).is_none() {
                    let _ = el.remove_attribute(k);
                    self.changed = true;
                }
            }
        }
        if let Some(c) = &b.canvas
            && let Some(s) = &mut dom.surface
        {
            self.changed |= s.update(c);
        }
        if b.markup.is_none() {
            let fly = !self.still && b.get("data-fly").is_some() && places(&a.kids) != places(&b.kids);
            let before = fly.then(|| places_in(el));
            self.kids(&a.kids, &b.kids, dom, b.get("data-flip").is_some() && !self.still);
            if let Some(before) = before {
                glide(dom.node.unchecked_ref(), &before);
            }
        }
        let el: &w::Element = dom.node.unchecked_ref();
        if let Some(v) = &b.value
            && !self.composing
            && get_value(el).is_some_and(|now| now != **v)
        {
            set_value(el, v);
            self.changed = true;
        }
        if let (Some(c), Some(i)) = (b.checked, el.dyn_ref::<w::HtmlInputElement>())
            && i.checked() != c
        {
            i.set_checked(c);
            self.changed = true;
        }
    }

    fn kids<M>(&mut self, a: &[Node<M>], b: &[Node<M>], dom: &mut Dom, flip: bool) {
        let key = |n: &Node<M>| n.el().and_then(|e| e.key.clone());
        let keyed = a.iter().chain(b).any(|n| key(n).is_some());
        if !keyed || (a.len() == b.len() && a.iter().zip(b).all(|(x, y)| key(x) == key(y))) {
            for (i, n) in b.iter().enumerate() {
                if i < a.len() {
                    self.patch(&a[i], n, &mut dom.kids[i]);
                } else {
                    let d = self.create(n);
                    let _ = dom.node.append_child(&d.node);
                    dom.kids.push(d);
                }
            }
            for d in dom.kids.drain(b.len()..) {
                let _ = dom.node.remove_child(&d.node);
                self.changed = true;
            }
            return;
        }

        self.changed = true;
        let before: HashMap<String, (f64, f64)> = if flip {
            a.iter().zip(&dom.kids).filter_map(|(n, d)| Some((key(n)?.into_owned(), corner(d.node.dyn_ref()?)))).collect()
        } else {
            HashMap::new()
        };
        let mut old: Vec<Option<Dom>> = dom.kids.drain(..).map(Some).collect();
        let old_owned: Vec<Option<String>> = a.iter().map(|n| key(n).map(|k| k.into_owned())).collect();
        let new_owned: Vec<Option<String>> = b.iter().map(|n| key(n).map(|k| k.into_owned())).collect();
        let old_keys: Vec<Option<&str>> = old_owned.iter().map(|k| k.as_deref()).collect();
        let new_keys: Vec<Option<&str>> = new_owned.iter().map(|k| k.as_deref()).collect();
        let mut kids: Vec<Dom> = Vec::with_capacity(b.len());
        for (n, slot) in b.iter().zip(crate::reconcile::plan(&old_keys, &new_keys)) {
            kids.push(match slot {
                crate::reconcile::Slot::Keep(i) => match old.get_mut(i).and_then(Option::take) {
                    Some(mut d) => {
                        self.patch(&a[i], n, &mut d);
                        d
                    }
                    None => self.create(n),
                },
                crate::reconcile::Slot::Fresh => self.create(n),
            });
        }
        for d in old.into_iter().flatten() {
            let _ = dom.node.remove_child(&d.node);
        }
        let mut next: Option<w::Node> = None;
        for d in kids.iter().rev() {
            if d.node.next_sibling() != next || d.node.parent_node().is_none() {
                let _ = dom.node.insert_before(&d.node, next.as_ref());
            }
            next = Some(d.node.clone());
        }
        if flip {
            let moved = |(n, d): (&Node<M>, &Dom)| {
                Some(Moved { from: *before.get(&*key(n)?)?, el: d.node.dyn_ref::<w::Element>()?.clone(), flies: false })
            };
            slide(b.iter().zip(&kids).filter_map(moved).collect());
        }
        dom.kids = kids;
    }
}

fn slide(moved: Vec<Moved>) {
    moved.iter().for_each(|m| js::stop_sliding(&m.el));
    let now: Vec<(f64, f64)> = moved.iter().map(|m| corner(&m.el)).collect();
    for (m, to) in moved.iter().zip(now) {
        let (x, y) = (m.from.0 - to.0, m.from.1 - to.1);
        if x.abs() > 1.0 || y.abs() > 1.0 {
            let (id, press) = if m.flies { ("fly", "none") } else { ("slide", "auto") };
            js::animate(
                &m.el,
                &format!(
                    r#"[{{"transform":"translate({x:.1}px,{y:.1}px)","zIndex":1,"pointerEvents":"{press}"}},{{"transform":"none","zIndex":1,"pointerEvents":"{press}"}}]"#
                ),
                &format!(r#"{{"id":"{id}","duration":{:.0},"easing":"cubic-bezier(.2,.8,.3,1)"}}"#, (150.0 + x.hypot(y) * 0.5).min(360.0)),
            );
        }
    }
}

pub fn glide(within: &w::Element, before: &Places) {
    let moved = |(k, el): (String, w::Element)| {
        let from = before.get(&k)?;
        let next_question = !from.open && is_open(&el);
        let flies = from.zone != zone_of(&el);
        (!next_question).then_some(Moved { from: from.at, el, flies })
    };
    slide(movable(within).into_iter().filter_map(moved).collect());
}

fn is_open(e: &w::Element) -> bool {
    e.has_attribute("data-drag")
}

fn zone_of(e: &w::Element) -> Option<String> {
    e.closest("[data-zone]").ok()??.get_attribute("data-zone")
}

fn places<M>(kids: &[Node<M>]) -> Vec<&str> {
    fn walk<'a, M>(kids: &'a [Node<M>], out: &mut Vec<&'a str>) {
        for e in kids.iter().filter_map(Node::el) {
            out.extend(e.get("data-zone"));
            out.extend(e.get("data-drag").or(e.get("data-tile")));
            walk(&e.kids, out);
        }
    }
    let mut out = Vec::new();
    walk(kids, &mut out);
    out
}

fn movable(el: &w::Element) -> Vec<(String, w::Element)> {
    let Ok(l) = el.query_selector_all("[data-drag],[data-tile]") else { return vec![] };
    let all: Vec<(String, w::Element)> = (0..l.length())
        .filter_map(|i| l.get(i)?.dyn_into::<w::Element>().ok())
        .filter_map(|e| Some((e.get_attribute("data-drag").or_else(|| e.get_attribute("data-tile"))?, e)))
        .collect();
    let mut times: HashMap<String, usize> = HashMap::new();
    for (k, _) in &all {
        *times.entry(k.clone()).or_default() += 1;
    }
    all.into_iter().filter(|(k, _)| times[k] == 1).collect()
}

pub fn places_in(el: &w::Element) -> Places {
    let spot = |e: &w::Element| Spot { at: corner(e), open: is_open(e), zone: zone_of(e).filter(|_| !js::is_flying(e)) };
    movable(el).into_iter().map(|(k, e)| (k, spot(&e))).collect()
}

fn corner(e: &w::Element) -> (f64, f64) {
    let r = e.get_bounding_client_rect();
    (r.left(), r.top())
}

fn set_style(el: &w::Element, css: &str) {
    el.unchecked_ref::<w::HtmlElement>().style().set_css_text(css);
}

pub fn get_value(el: &w::Element) -> Option<String> {
    if let Some(i) = el.dyn_ref::<w::HtmlInputElement>() {
        return (i.type_() != "file").then(|| i.value());
    }
    if let Some(i) = el.dyn_ref::<w::HtmlTextAreaElement>() {
        return Some(i.value());
    }
    el.dyn_ref::<w::HtmlSelectElement>().map(|i| i.value())
}

fn set_value(el: &w::Element, v: &str) {
    if let Some(i) = el.dyn_ref::<w::HtmlInputElement>() {
        i.set_value(v);
    } else if let Some(i) = el.dyn_ref::<w::HtmlTextAreaElement>() {
        i.set_value(v);
    } else if let Some(i) = el.dyn_ref::<w::HtmlSelectElement>() {
        i.set_value(v);
    }
}

impl Dom {
    pub fn path_to(&self, target: &w::Node) -> Option<Vec<usize>> {
        let mut up = vec![target.clone()];
        while up[up.len() - 1] != self.node {
            let p = up[up.len() - 1].parent_node()?;
            up.push(p);
        }
        up.pop();
        let mut at = self;
        let mut path = Vec::new();
        for n in up.iter().rev() {
            let Some(i) = at.kids.iter().position(|k| k.node == *n) else { break };
            path.push(i);
            at = &at.kids[i];
        }
        Some(path)
    }
    pub fn at(&self, path: &[usize]) -> &Dom {
        path.iter().fold(self, |d, i| &d.kids[*i])
    }
    pub fn surfaces(&mut self, f: &mut dyn FnMut(&mut Surface)) {
        if let Some(s) = &mut self.surface {
            f(s);
        }
        for k in &mut self.kids {
            k.surfaces(f);
        }
    }
}
