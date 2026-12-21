//! Changes the page to match a tree of [`Node`].

use super::js;
use super::paint::Surface;
use crate::node::{El, Node, On};
use std::collections::HashMap;
use wasm_bindgen::JsCast;
use web_sys as w;

/// The page element behind each node of the tree, with the same shape as the tree.
pub struct Dom {
    pub node: w::Node,
    pub kids: Vec<Dom>,
    pub surface: Option<Surface>,
}

const SVG: &str = "http://www.w3.org/2000/svg";

/// What a patch needs to know and what it found out.
pub struct Patch<'a> {
    pub doc: &'a w::Document,
    /// The learner is in the middle of an input-method composition: leave text fields alone.
    pub composing: bool,
    pub changed: bool,
    /// Reduced motion: lists are reordered without sliding.
    pub still: bool,
    /// A tile that was just dropped, and where the learner let go of it.
    pub dropped: Option<(String, (f64, f64))>,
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
            // The finger draws or drags; it does not scroll the page.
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
        // After the children, so that a select already has its options.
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
            // Tiles that moved from one place to another slide there. The page is measured
            // only when a tile really moved.
            let fly = !self.still && b.get("data-fly").is_some() && places(&a.kids) != places(&b.kids);
            let before = if fly { corners(el) } else { HashMap::new() };
            self.kids(&a.kids, &b.kids, dom, b.get("data-flip").is_some() && !self.still);
            if fly {
                let dropped = self.dropped.take();
                for (k, e) in draggables(dom.node.unchecked_ref()) {
                    let from = dropped.as_ref().filter(|(d, _)| *d == k).map(|(_, p)| *p).or_else(|| before.get(&k).copied());
                    slide(&e, from);
                }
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
        // Reuse elements by key, so that a moved tile stays the same tile.
        self.changed = true;
        let before: HashMap<String, (f64, f64)> = if flip {
            a.iter().zip(&dom.kids).filter_map(|(n, d)| Some((key(n)?.into_owned(), corner(&d.node)?))).collect()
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
        for (n, d) in b.iter().zip(&kids) {
            if let (Some(k), Some(e)) = (key(n), d.node.dyn_ref::<w::Element>()) {
                slide(e, before.get(&*k).copied());
            }
        }
        dom.kids = kids;
    }
}

/// Moves an element from where it was to where it is now.
fn slide(e: &w::Element, from: Option<(f64, f64)>) {
    if let (Some((x, y)), Some((nx, ny))) = (from, corner(e))
        && ((x - nx).abs() > 1.0 || (y - ny).abs() > 1.0)
    {
        js::animate(
            e,
            &format!(r#"[{{"transform":"translate({:.1}px,{:.1}px)"}},{{"transform":"none"}}]"#, x - nx, y - ny),
            r#"{"duration":170,"easing":"cubic-bezier(.2,.8,.3,1)"}"#,
        );
    }
}

/// Which tile lies in which zone, in order.
fn places<M>(kids: &[Node<M>]) -> Vec<&str> {
    fn walk<'a, M>(kids: &'a [Node<M>], out: &mut Vec<&'a str>) {
        for e in kids.iter().filter_map(Node::el) {
            out.extend(e.get("data-zone"));
            out.extend(e.get("data-drag"));
            walk(&e.kids, out);
        }
    }
    let mut out = Vec::new();
    walk(kids, &mut out);
    out
}

fn draggables(el: &w::Element) -> Vec<(String, w::Element)> {
    let Ok(l) = el.query_selector_all("[data-drag]") else { return vec![] };
    (0..l.length())
        .filter_map(|i| l.get(i)?.dyn_into::<w::Element>().ok())
        .filter_map(|e| Some((e.get_attribute("data-drag")?, e)))
        .collect()
}

fn corners(el: &w::Element) -> HashMap<String, (f64, f64)> {
    draggables(el).into_iter().filter_map(|(k, e)| Some((k, corner(&e)?))).collect()
}

fn corner(n: &w::Node) -> Option<(f64, f64)> {
    let r = n.dyn_ref::<w::Element>()?.get_bounding_client_rect();
    Some((r.left(), r.top()))
}

/// Goes through the style object, which a strict content policy allows.
fn set_style(el: &w::Element, css: &str) {
    el.unchecked_ref::<w::HtmlElement>().style().set_css_text(css);
}

pub fn get_value(el: &w::Element) -> Option<String> {
    if let Some(i) = el.dyn_ref::<w::HtmlInputElement>() {
        // A file field has no text to set.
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
    /// The child indexes that lead from here to `target`. It stops early at markup whose
    /// inside is not part of the tree.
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
