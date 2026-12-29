use super::js;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

const ID: &str = "tsumugu-print";
const SHORTER: f32 = 0.4;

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

pub fn print(pages: &[String], mm: (f32, f32)) {
    clear();
    let doc = js::doc();
    let (Some(body), Ok(sheets)) = (doc.body(), doc.create_element("div")) else { return };
    sheets.set_id(ID);
    sheets.set_attribute("aria-hidden", "true").ok();
    sheets.set_inner_html(&(style(mm) + &pages.concat()));
    if body.append_child(&sheets).is_err() {
        return;
    }
    js::later(60.0, || {
        let win = js::win();
        let done = Closure::once_into_js(clear);
        let once = js::object(&[("once", true.into())]);
        js::call(&win, "addEventListener", &["afterprint".into(), done.unchecked_into(), once]);
        let _ = win.print();
    });
}
