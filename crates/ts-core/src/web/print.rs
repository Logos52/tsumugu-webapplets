use super::js;
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

const ID: &str = "tsumugu-print";
const SHORTER: f32 = 0.4;
const OPENS_WITHIN: f64 = 700.0;

fn style((w, h): (f32, f32)) -> String {
    let high = h - SHORTER;
    format!(
        "<style>@media screen{{#{ID}{{display:none}}}}@page{{size:{w}mm {h}mm;margin:0}}@media print{{html,body{{display:block!important;height:auto!important;min-height:0!important;margin:0!important;padding:0!important;overflow:visible!important;background:#fff!important}}body>:not(#{ID}){{display:none!important}}#{ID}{{display:block}}#{ID}>svg{{display:block;width:{w}mm;height:{high}mm;break-inside:avoid;break-after:page}}#{ID}>svg:last-child{{break-after:auto}}}}</style>"
    )
}

fn clear() {
    if let Some(old) = js::doc().get_element_by_id(ID) {
        old.remove();
    }
}

fn once(event: &str, f: impl FnOnce() + 'static) {
    let only = js::object(&[("once", true.into())]);
    js::call(&js::win(), "addEventListener", &[event.into(), Closure::once_into_js(f).unchecked_into(), only]);
}

pub fn print(pages: &[String], mm: (f32, f32), tell: Rc<dyn Fn(bool)>) {
    clear();
    let doc = js::doc();
    let (Some(body), Ok(sheets)) = (doc.body(), doc.create_element("div")) else { return tell(false) };
    sheets.set_id(ID);
    sheets.set_attribute("aria-hidden", "true").ok();
    sheets.set_inner_html(&(style(mm) + &pages.concat()));
    if body.append_child(&sheets).is_err() {
        return tell(false);
    }
    js::later(60.0, move || {
        let opened = Rc::new(Cell::new(false));
        let seen = opened.clone();
        once("beforeprint", move || seen.set(true));
        once("afterprint", clear);
        let _ = js::win().print();
        js::later(OPENS_WITHIN, move || {
            if !opened.get() {
                clear();
            }
            tell(opened.get());
        });
    });
}
