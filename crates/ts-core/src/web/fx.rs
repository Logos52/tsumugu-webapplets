use super::js;
use crate::app::Fx;
use web_sys as w;

pub fn show(fx: &Fx, root: &w::ShadowRoot) {
    let Some(el) = root.get_element_by_id(fx.at()) else { return };
    match fx {
        Fx::Shake { .. } => js::animate(
            &el,
            r#"[{"transform":"none"},{"transform":"translateX(-5px)"},{"transform":"translateX(4px)"},{"transform":"translateX(-2px)"},{"transform":"none"}]"#,
            r#"{"duration":220,"easing":"ease-out"}"#,
        ),
        Fx::Pop { .. } => js::animate(
            &el,
            r#"[{"transform":"scale(.98)"},{"transform":"scale(1.02)"},{"transform":"none"}]"#,
            r#"{"duration":160,"easing":"ease-out"}"#,
        ),
    }
}
