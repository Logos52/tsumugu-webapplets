//! Short visual effects drawn over the applet.

use super::js;
use crate::app::Fx;
use crate::rng::Rng;
use wasm_bindgen::JsCast;
use web_sys as w;

fn ink_var(i: crate::draw::Ink) -> String {
    use crate::draw::Ink::*;
    match i {
        Ok => "var(--ok)".into(),
        Bad => "var(--bad)".into(),
        Warn => "var(--warn)".into(),
        Accent => "var(--accent)".into(),
        Muted => "var(--muted)".into(),
        Role(r) => format!("var(--{})", super::paint::role_var(r)),
        Rgb(r, g, b) => format!("rgb({r} {g} {b})"),
        _ => "var(--fg)".into(),
    }
}

/// `layer` covers the applet and ignores the pointer. `n` makes each burst different.
pub fn show(fx: &Fx, root: &w::ShadowRoot, layer: &w::Element, n: u64) {
    let (Fx::Stamp { at, .. } | Fx::Burst { at, .. } | Fx::Shake { at } | Fx::Pop { at } | Fx::Float { at, .. }) = fx;
    let Some(el) = root.get_element_by_id(at) else { return };
    let (r, o) = (el.get_bounding_client_rect(), layer.get_bounding_client_rect());
    let (cx, cy) = (r.left() - o.left() + r.width() / 2.0, r.top() - o.top() + r.height() / 2.0);
    let piece = |class: &str, x: f64, y: f64, text: &str, frames: &str, ms: f64, ease: &str| {
        let Ok(p) = js::doc().create_element("div") else { return };
        p.set_class_name(class);
        p.set_text_content(Some(text));
        let s = p.unchecked_ref::<w::HtmlElement>().style();
        let _ = s.set_property("left", &format!("{x:.1}px"));
        let _ = s.set_property("top", &format!("{y:.1}px"));
        if let Fx::Burst { ink, .. } | Fx::Float { ink, .. } = fx {
            let _ = s.set_property("--ink", &ink_var(*ink));
        }
        let _ = layer.append_child(&p);
        js::animate(&p, frames, &format!(r#"{{"duration":{ms},"easing":"{ease}","fill":"forwards"}}"#));
        js::later(ms + 30.0, move || p.remove());
    };
    match fx {
        Fx::Shake { .. } => js::animate(
            &el,
            r#"[{"transform":"none"},{"transform":"translateX(-7px)"},{"transform":"translateX(6px)"},{"transform":"translateX(-4px)"},{"transform":"translateX(2px)"},{"transform":"none"}]"#,
            r#"{"duration":300,"easing":"ease-out"}"#,
        ),
        Fx::Pop { .. } => js::animate(
            &el,
            r#"[{"transform":"scale(.94)"},{"transform":"scale(1.06)"},{"transform":"none"}]"#,
            r#"{"duration":240,"easing":"cubic-bezier(.2,.9,.3,1.2)"}"#,
        ),
        Fx::Stamp { text, .. } => {
            // It lands at the top right corner, so that it does not hide the answer.
            let (x, y) = (r.right() - o.left() - 14.0, r.top() - o.top() + 10.0);
            piece(
                "seal",
                x,
                y,
                text,
                r#"[{"transform":"translate(-50%,-50%) rotate(-14deg) scale(2.1)","opacity":0},{"transform":"translate(-50%,-50%) rotate(-8deg) scale(.94)","opacity":1,"offset":0.14},{"transform":"translate(-50%,-50%) rotate(-8deg) scale(1)","opacity":1,"offset":0.2},{"transform":"translate(-50%,-50%) rotate(-8deg) scale(1)","opacity":1,"offset":0.8},{"transform":"translate(-50%,-50%) rotate(-8deg) scale(1)","opacity":0}]"#,
                1150.0,
                "linear",
            );
        }
        Fx::Float { text, .. } => piece(
            "float",
            cx,
            r.top() - o.top(),
            text,
            r#"[{"transform":"translate(-50%,0)","opacity":0},{"transform":"translate(-50%,-14px)","opacity":1,"offset":0.2},{"transform":"translate(-50%,-44px)","opacity":0}]"#,
            900.0,
            "ease-out",
        ),
        Fx::Burst { .. } => {
            let mut g = Rng::new(n);
            for i in 0..14 {
                let a = (f64::from(i) + g.f64()) / 14.0 * std::f64::consts::TAU;
                let d = 34.0 + g.f64() * 46.0 + r.width().min(120.0) * 0.3;
                let (x, y, turn) = (a.cos() * d, a.sin() * d, (g.f64() - 0.5) * 420.0);
                piece(
                    "bit",
                    cx,
                    cy,
                    "",
                    &format!(
                        r#"[{{"transform":"translate(-50%,-50%) scale(1)","opacity":1}},{{"transform":"translate(calc(-50% + {x:.0}px),calc(-50% + {y:.0}px)) rotate({turn:.0}deg) scale(.35)","opacity":0}}]"#
                    ),
                    520.0 + g.f64() * 220.0,
                    "cubic-bezier(.1,.7,.3,1)",
                );
            }
        }
    }
}
