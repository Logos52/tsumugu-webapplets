//! Dragging with mouse, finger or pen. The same tiles and zones also work with taps and
//! with the keyboard; that part is in the engine.

use super::{Rt, js};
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
    /// Where the pointer went down, and where it took hold inside the tile.
    from: (f64, f64),
    grip: (f64, f64),
    /// The copy that follows the pointer, once the pointer has moved far enough.
    ghost: Option<w::HtmlElement>,
    over: Option<(w::Element, usize)>,
    caret: Option<w::HtmlElement>,
}

/// How far the pointer moves before a press becomes a drag.
const START: f64 = 7.0;

impl<A: Applet> Rt<A> {
    /// True when the pointer went down on a tile.
    pub(super) fn drag_start(&self, e: &w::PointerEvent) -> bool {
        let Some(t) = e.target().and_then(|t| t.dyn_into::<w::Element>().ok()) else { return false };
        let Ok(Some(el)) = t.closest("[data-drag]") else { return false };
        if el.has_attribute("disabled") {
            return false;
        }
        let r = el.get_bounding_client_rect();
        let p = (f64::from(e.client_x()), f64::from(e.client_y()));
        *self.drag.borrow_mut() = Some(Drag {
            pointer: e.pointer_id(),
            payload: el.get_attribute("data-drag").unwrap_or_default(),
            el: el.unchecked_into(),
            from: p,
            grip: (p.0 - r.left(), p.1 - r.top()),
            ghost: None,
            over: None,
            caret: None,
        });
        true
    }

    pub(super) fn drag_move(self: &Rc<Self>, e: &w::PointerEvent) {
        let mut slot = self.drag.borrow_mut();
        let Some(d) = slot.as_mut().filter(|d| d.pointer == e.pointer_id()) else { return };
        let p = (f64::from(e.client_x()), f64::from(e.client_y()));
        let mut lifted = None;
        if d.ghost.is_none() {
            if (p.0 - d.from.0).hypot(p.1 - d.from.1) < START {
                return;
            }
            let r = d.el.get_bounding_client_rect();
            let Ok(g) = d.el.clone_node_with_deep(true) else { return };
            let g: w::HtmlElement = g.unchecked_into();
            for a in ["id", "data-drag", "data-hotkey"] {
                let _ = g.remove_attribute(a);
            }
            let _ = g.class_list().add_1("ghost");
            let s = g.style();
            for (k, v) in
                [("width", format!("{}px", r.width())), ("height", format!("{}px", r.height())), ("left", "0".into()), ("top", "0".into())]
            {
                let _ = s.set_property(k, &v);
            }
            let _ = self.layer.append_child(&g);
            d.ghost = Some(g);
            lifted = Some(d.payload.clone());
        }
        if let Some(g) = &d.ghost {
            // The layer is fixed to the applet, not to the window.
            let o = self.layer.get_bounding_client_rect();
            let (x, y) = (p.0 - d.grip.0 - o.left(), p.1 - d.grip.1 - o.top());
            let _ = g.style().set_property("transform", &format!("translate3d({x:.1}px,{y:.1}px,0) scale(1.04) rotate(-1.2deg)"));
        }
        let zone = self.root.element_from_point(p.0 as f32, p.1 as f32).and_then(|t| t.closest("[data-zone]").ok().flatten());
        let over = zone.map(|z| {
            let n = index_at(&z, &d.payload, p);
            (z, n)
        });
        if over != d.over {
            if let Some((z, _)) = &d.over {
                let _ = z.class_list().remove_1("over");
            }
            if let Some(c) = d.caret.take() {
                c.remove();
            }
            if let Some((z, n)) = &over {
                let _ = z.class_list().add_1("over");
                d.caret = caret(z, &self.layer, &d.payload, *n);
            }
            d.over = over;
        }
        // Scroll when the tile is held near the edge of the window.
        let win = js::win();
        let h = win.inner_height().ok().and_then(|h| h.as_f64()).unwrap_or(0.0);
        if h > 0.0 && (p.1 < 44.0 || p.1 > h - 44.0) {
            win.scroll_by_with_x_and_y(0.0, if p.1 < 44.0 { -10.0 } else { 10.0 });
        }
        drop(slot);
        e.prevent_default();
        if let Some(payload) = lifted {
            self.post(vec![Root::Shell(ShellMsg::Pick(payload))]);
        }
    }

    pub(super) fn drag_end(self: &Rc<Self>, e: &w::PointerEvent, dropped: bool) {
        let d = {
            let mut slot = self.drag.borrow_mut();
            if slot.as_ref().is_none_or(|d| d.pointer != e.pointer_id()) {
                return;
            }
            slot.take().expect("checked above")
        };
        if let Some((z, _)) = &d.over {
            let _ = z.class_list().remove_1("over");
        }
        if let Some(c) = d.caret {
            c.remove();
        }
        let Some(g) = d.ghost else { return };
        // The browser also reports a click at the end of a drag.
        self.swallow_click.set(true);
        let me = self.clone();
        js::later(0.0, move || me.swallow_click.set(false));
        if let (true, Some((z, n))) = (dropped, d.over) {
            let r = g.get_bounding_client_rect();
            *self.dropped.borrow_mut() = Some((d.payload.clone(), (r.left(), r.top())));
            g.remove();
            if let Some(path) = self.path_of(&z) {
                let ev = Event { payload: d.payload, index: n, ..Event::default() };
                self.fire(&path, On::Drop, &ev, e.time_stamp());
                return;
            }
        }
        // Not on a zone: the tile goes back to its place.
        let (r, o) = (d.el.get_bounding_client_rect(), self.layer.get_bounding_client_rect());
        let now = g.style().get_property_value("transform").unwrap_or_default();
        js::animate(
            &g,
            &format!(
                r#"[{{"transform":"{now}"}},{{"transform":"translate3d({:.1}px,{:.1}px,0)"}}]"#,
                r.left() - o.left(),
                r.top() - o.top()
            ),
            r#"{"duration":160,"easing":"ease-out","fill":"forwards"}"#,
        );
        js::later(165.0, move || g.remove());
        self.post(vec![Root::Shell(ShellMsg::Unpick)]);
    }
}

fn tiles(zone: &w::Element, without: &str) -> Vec<w::DomRect> {
    let Ok(l) = zone.query_selector_all("[data-drag]") else { return vec![] };
    (0..l.length())
        .filter_map(|i| l.get(i)?.dyn_into::<w::Element>().ok())
        .filter(|e| e.get_attribute("data-drag").as_deref() != Some(without))
        .map(|e| e.get_bounding_client_rect())
        .collect()
}

/// How many tiles of the zone lie before the point, in reading order.
fn index_at(zone: &w::Element, payload: &str, p: (f64, f64)) -> usize {
    let list = tiles(zone, payload);
    // In a column every tile starts at the same left edge, so the height decides.
    let column = list.len() > 1 && list.windows(2).all(|w| w[1].top() >= w[0].bottom() - 2.0);
    list.iter()
        .filter(|r| {
            if column {
                p.1 > r.top() + r.height() / 2.0
            } else {
                p.1 > r.bottom() || (p.1 >= r.top() - 4.0 && p.0 > r.left() + r.width() / 2.0)
            }
        })
        .count()
}

/// A bar that shows where the tile will go.
fn caret(zone: &w::Element, layer: &w::Element, payload: &str, n: usize) -> Option<w::HtmlElement> {
    if !zone.has_attribute("data-ordered") {
        return None;
    }
    let list = tiles(zone, payload);
    let o = layer.get_bounding_client_rect();
    let column = list.len() > 1 && list.windows(2).all(|w| w[1].top() >= w[0].bottom() - 2.0);
    let (x, y, wd, h) = match (list.get(n), list.last()) {
        (Some(r), _) if column => (r.left(), r.top() - 5.0, r.width(), 4.0),
        (None, Some(r)) if column => (r.left(), r.bottom() + 1.0, r.width(), 4.0),
        (Some(r), _) => (r.left() - 5.0, r.top(), 4.0, r.height()),
        (None, Some(r)) => (r.right() + 1.0, r.top(), 4.0, r.height()),
        (None, None) => return None,
    };
    let c: w::HtmlElement = js::doc().create_element("div").ok()?.unchecked_into();
    c.set_class_name("caret");
    c.style().set_css_text(&format!("left:{:.1}px;top:{:.1}px;width:{wd:.1}px;height:{h:.1}px", x - o.left(), y - o.top()));
    let _ = layer.append_child(&c);
    Some(c)
}
