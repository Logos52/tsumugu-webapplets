use super::{Rt, dom, js};
use crate::app::Applet;
use crate::engine::Root;
use crate::node::{Event, On};
use crate::shell::ShellMsg;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys as w;

pub struct Drag {
    pointer: i32,
    payload: String,
    el: w::HtmlElement,

    from: (f64, f64),
    grip: (f64, f64),
    size: (f64, f64),

    ghost: Option<w::HtmlElement>,
    over: Spot,
    left: Option<(Spot, (f64, f64))>,
    hole: Option<w::HtmlElement>,

    at: (f64, f64),
    edge: Option<f64>,
}

type Spot = Option<(w::Element, usize)>;

const START: f64 = 7.0;

const EDGE: f64 = 64.0;
const EDGE_SPEED: f64 = 0.6;

impl Drag {
    fn lift(&mut self, layer: &w::Element) -> Option<()> {
        let r = self.el.get_bounding_client_rect();
        let ghost: w::HtmlElement = self.el.clone_node_with_deep(true).ok()?.unchecked_into();
        for a in ["id", "data-drag", "data-hotkey"] {
            let _ = ghost.remove_attribute(a);
        }
        let _ = ghost.class_list().add_1("ghost");
        self.size = (r.width(), r.height());
        size(&ghost, self.size);
        let _ = layer.append_child(&ghost);
        self.ghost = Some(ghost);
        let row = self.el.closest("[data-ordered]").ok().flatten();
        let own = row.and_then(|z| {
            let at = tiles(&z, "").iter().position(|e| *e == self.el)?;
            Some((z, at))
        });
        let _ = self.el.set_attribute("data-held", if own.is_some() { "out" } else { "" });
        self.go_over(own);
        Some(())
    }

    fn toward_edge(&self, p: (f64, f64)) -> Option<f64> {
        let h = js::win().inner_height().ok().and_then(|h| h.as_f64()).filter(|h| *h > 4.0 * EDGE)?;
        if p.1 < EDGE.min(self.from.1 - START) { Some(-1.0) } else { (p.1 > (h - EDGE).max(self.from.1 + START)).then_some(1.0) }
    }

    fn trembles(&self, to: &Spot, p: (f64, f64)) -> bool {
        self.left.as_ref().is_some_and(|(spot, at)| spot == to && (p.0 - at.0).hypot(p.1 - at.1) < START)
    }

    fn go_over(&mut self, over: Spot) {
        if let Some((z, _)) = &self.over {
            let _ = z.remove_attribute("data-over");
        }
        if let Some(h) = self.hole.take() {
            h.remove();
        }
        if let Some((z, n)) = &over {
            let _ = z.set_attribute("data-over", "");
            self.hole = self.open(z, *n);
        }
        self.over = over;
    }

    fn open(&self, zone: &w::Element, n: usize) -> Option<w::HtmlElement> {
        if !zone.has_attribute("data-ordered") {
            return None;
        }
        let hole: w::HtmlElement = js::doc().create_element("div").ok()?.unchecked_into();
        hole.set_class_name("hole");
        size(&hole, self.size);
        let list = tiles(zone, &self.payload);
        let _ = match (list.get(n), list.last()) {
            (Some(e), _) => e.before_with_node_1(&hole),
            (None, Some(e)) => e.after_with_node_1(&hole),
            (None, None) => zone.append_child(&hole).map(|_| ()),
        };
        Some(hole)
    }

    fn is_still_there(&self) -> bool {
        self.el.is_connected() && self.el.get_attribute("data-drag").as_deref() == Some(self.payload.as_str())
    }

    fn put_down(&mut self) {
        self.go_over(None);
        let _ = self.el.remove_attribute("data-held");
        if let Some(g) = self.ghost.take() {
            g.remove();
        }
    }
}

fn size(e: &w::HtmlElement, (width, height): (f64, f64)) {
    let _ = e.style().set_property("width", &format!("{width}px"));
    let _ = e.style().set_property("height", &format!("{height}px"));
}

impl<A: Applet> Rt<A> {
    fn let_go(self: &Rc<Self>) {
        let old = self.drag.borrow_mut().take();
        if let Some(mut d) = old.filter(|d| d.ghost.is_some()) {
            d.put_down();
            self.post(vec![Root::Shell(ShellMsg::Unpick)]);
        }
    }

    pub(super) fn drag_start(self: &Rc<Self>, e: &w::PointerEvent) -> bool {
        let Some(t) = e.target().and_then(|t| t.dyn_into::<w::Element>().ok()) else { return false };
        let Ok(Some(el)) = t.closest("[data-drag]") else { return false };
        if el.has_attribute("disabled") {
            return false;
        }
        if self.drag.borrow().is_some() {
            if !e.is_primary() {
                return true;
            }
            self.let_go();
        }
        let r = el.get_bounding_client_rect();
        let p = (f64::from(e.client_x()), f64::from(e.client_y()));
        *self.drag.borrow_mut() = Some(Drag {
            pointer: e.pointer_id(),
            payload: el.get_attribute("data-drag").unwrap_or_default(),
            el: el.unchecked_into(),
            from: p,
            grip: (p.0 - r.left(), p.1 - r.top()),
            size: (r.width(), r.height()),
            ghost: None,
            over: None,
            left: None,
            hole: None,
            at: p,
            edge: None,
        });
        true
    }

    pub(super) fn drag_move(self: &Rc<Self>, e: &w::PointerEvent) {
        if self.drag.borrow().as_ref().is_none_or(|d| d.pointer != e.pointer_id()) {
            return;
        }
        if self.drag_to((f64::from(e.client_x()), f64::from(e.client_y()))) {
            e.prevent_default();
        }
    }

    fn drag_to(self: &Rc<Self>, p: (f64, f64)) -> bool {
        let mut slot = self.drag.borrow_mut();
        let Some(d) = slot.as_mut() else { return false };
        d.at = p;
        let places = || (!self.engine.borrow().still).then(|| dom::places_in(&self.mount));
        let lifted = d.ghost.is_none();
        let mut before = None;
        if lifted {
            if (p.0 - d.from.0).hypot(p.1 - d.from.1) < START {
                return false;
            }
            before = places();
            if d.lift(&self.layer).is_none() {
                return false;
            }
        }
        if let Some(g) = &d.ghost {
            let o = self.layer.get_bounding_client_rect();
            let (x, y) = (p.0 - d.grip.0 - o.left(), p.1 - d.grip.1 - o.top());
            let _ = g.style().set_property("transform", &format!("translate3d({x:.1}px,{y:.1}px,0) scale(1.04) rotate(-1.2deg)"));
        }
        let under = self.root.element_from_point(p.0 as f32, p.1 as f32).and_then(|t| t.closest("[data-zone]").ok().flatten());
        let over = under.or_else(|| self.only_list()).map(|z| {
            let n = index_at(&z, &d.payload, p);
            (z, n)
        });
        if over != d.over && !d.trembles(&over, p) {
            let before = before.or_else(places);
            d.left = Some((d.over.clone(), p));
            d.go_over(over);
            if let Some(before) = before {
                dom::glide(&self.mount, &before);
            }
        }
        if d.edge.is_none() && d.toward_edge(p).is_some() {
            d.edge = Some(js::now());
            let me = self.clone();
            js::next_frame(move || me.scroll_at_the_edge());
        }
        let payload = lifted.then(|| d.payload.clone());
        drop(slot);
        if let Some(payload) = payload {
            if let Some(stage) = self.root.get_element_by_id("ts-stage") {
                js::call(&stage, "focus", &[js::object(&[("preventScroll", true.into())])]);
            }
            self.post(vec![Root::Shell(ShellMsg::Pick(payload))]);
        }
        true
    }

    fn only_list(&self) -> Option<w::Element> {
        let zones = self.mount.query_selector_all("[data-zone]").ok()?;
        zones.get(0)?.dyn_into::<w::Element>().ok().filter(|z| zones.length() == 1 && z.has_attribute("data-ordered"))
    }

    fn scroll_at_the_edge(self: &Rc<Self>) {
        let (at, since, side) = {
            let mut slot = self.drag.borrow_mut();
            let Some(d) = slot.as_mut() else { return };
            let since = d.edge.take().unwrap_or_default();
            let Some(side) = d.toward_edge(d.at) else { return };
            (d.at, since, side)
        };
        let far = (js::now() - since).clamp(4.0, 40.0) * EDGE_SPEED;
        js::win().scroll_by_with_x_and_y(0.0, side * far);
        self.drag_to(at);
    }

    pub(super) fn drag_end(self: &Rc<Self>, e: &w::PointerEvent, dropped: bool) {
        let mut d = {
            let mut slot = self.drag.borrow_mut();
            if slot.as_ref().is_none_or(|d| d.pointer != e.pointer_id()) {
                return;
            }
            slot.take().expect("checked above")
        };
        let Some(g) = &d.ghost else { return };

        self.swallow_click.set(true);
        let me = self.clone();
        js::later(0.0, move || me.swallow_click.set(false));
        let mut places = dom::places_in(&self.mount);
        let r = g.get_bounding_client_rect();
        places.insert(d.payload.clone(), dom::Spot { at: (r.left(), r.top()), open: true, zone: None });
        *self.dropped.borrow_mut() = Some(places);
        let to = d.over.clone().filter(|_| dropped && d.is_still_there());
        d.put_down();
        if let Some((zone, index)) = to
            && let Some(path) = self.path_of(&zone)
        {
            let ev = Event { payload: d.payload, index, ..Event::default() };
            self.fire(&path, On::Drop, &ev, e.time_stamp());
        } else {
            self.post(vec![Root::Shell(ShellMsg::Unpick)]);
        }
    }
}

fn tiles(zone: &w::Element, without: &str) -> Vec<w::HtmlElement> {
    let Ok(l) = zone.query_selector_all("[data-drag]") else { return vec![] };
    (0..l.length())
        .filter_map(|i| l.get(i)?.dyn_into::<w::HtmlElement>().ok())
        .filter(|e| e.get_attribute("data-drag").as_deref() != Some(without))
        .collect()
}

struct Place {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

fn at_rest(e: &w::HtmlElement, zone: &w::Element) -> Place {
    if e.offset_parent().as_ref() != Some(zone) {
        let r = e.get_bounding_client_rect();
        return Place { left: r.left(), top: r.top(), width: r.width(), height: r.height() };
    }
    let z = zone.get_bounding_client_rect();
    Place {
        left: z.left() + f64::from(zone.client_left() + e.offset_left()),
        top: z.top() + f64::from(zone.client_top() + e.offset_top()),
        width: f64::from(e.offset_width()),
        height: f64::from(e.offset_height()),
    }
}

fn index_at(zone: &w::Element, payload: &str, p: (f64, f64)) -> usize {
    let list: Vec<Place> = tiles(zone, payload).iter().map(|e| at_rest(e, zone)).collect();
    let bottom = |r: &Place| r.top + r.height;
    let column = list.len() > 1 && list.windows(2).all(|w| w[1].top >= bottom(&w[0]) - 2.0);
    list.iter()
        .filter(
            |r| {
                if column { p.1 > r.top + r.height / 2.0 } else { p.1 > bottom(r) || (p.1 >= r.top - 4.0 && p.0 > r.left + r.width / 2.0) }
            },
        )
        .count()
}
