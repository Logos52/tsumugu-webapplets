use super::js;
use crate::draw::{Align, Canvas, Draw, Font, Ink, Pt, Xf};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use ts_packs::Role;
use wasm_bindgen::{Clamped, JsCast, JsValue};
use web_sys as w;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Palette {
    colours: HashMap<&'static str, String>,
    ui: String,
    zh: String,
}

const NAMES: [&str; 28] = [
    "fg",
    "muted",
    "faint",
    "line",
    "paper",
    "accent",
    "ok",
    "bad",
    "warn",
    "grid",
    "field",
    "role-subject",
    "role-time",
    "role-place",
    "role-manner",
    "role-verb",
    "role-object",
    "role-complement",
    "role-marker",
    "role-particle",
    "role-adverb",
    "role-auxiliary",
    "role-number",
    "role-measure",
    "role-connector",
    "role-question",
    "role-adjective",
    "role-punct",
];

impl Palette {
    pub fn read(mount: &w::Element) -> Palette {
        let Ok(probe) = js::doc().create_element("span") else { return Palette::default() };
        let style = probe.unchecked_ref::<w::HtmlElement>().style();
        let _ = style.set_property("position", "absolute");
        let _ = mount.append_child(&probe);
        let mut out = Palette::default();
        if let Ok(Some(now)) = js::win().get_computed_style(&probe) {
            for n in NAMES {
                let _ = style.set_property("color", &format!("var(--{n})"));
                out.colours.insert(n, now.get_property_value("color").unwrap_or_default());
            }
            let font = |n: &str| now.get_property_value(n).unwrap_or_default().trim().to_string();
            (out.ui, out.zh) = (font("--font-ui"), font("--font-zh"));
        }
        probe.remove();
        out
    }
    fn ink(&self, i: Ink) -> String {
        let name = match i {
            Ink::Fg => "fg",
            Ink::Muted => "muted",
            Ink::Faint => "faint",
            Ink::Line => "line",
            Ink::Surface => "paper",
            Ink::Accent => "accent",
            Ink::Ok => "ok",
            Ink::Bad => "bad",
            Ink::Warn => "warn",
            Ink::Grid => "grid",
            Ink::Field => "field",
            Ink::Role(r) => role_var(r),
            Ink::Rgb(r, g, b) => return format!("rgb({r} {g} {b})"),
        };
        self.colours.get(name).cloned().unwrap_or_default()
    }
    fn font(&self, f: Font) -> &str {
        match f {
            Font::Ui => &self.ui,
            Font::Zh => &self.zh,
            Font::Named(n) => n,
        }
    }
}

pub fn role_var(r: Role) -> &'static str {
    match r {
        Role::Subject => "role-subject",
        Role::Time => "role-time",
        Role::Place => "role-place",
        Role::Manner => "role-manner",
        Role::Verb => "role-verb",
        Role::Object => "role-object",
        Role::Complement => "role-complement",
        Role::Marker => "role-marker",
        Role::Particle => "role-particle",
        Role::Adverb => "role-adverb",
        Role::Auxiliary => "role-auxiliary",
        Role::Number => "role-number",
        Role::Measure => "role-measure",
        Role::Connector => "role-connector",
        Role::Question => "role-question",
        Role::Adjective => "role-adjective",
        Role::Punct => "role-punct",
    }
}

pub struct Surface {
    el: w::HtmlCanvasElement,
    ctx: Option<w::CanvasRenderingContext2d>,
    want: Canvas,

    px: (u32, u32),
    pub stale: bool,
}

impl Surface {
    pub fn new(el: &w::HtmlCanvasElement, c: &Canvas) -> Surface {
        let _ = el.unchecked_ref::<w::HtmlElement>().style().set_property("aspect-ratio", &format!("{} / {}", c.w, c.h));
        let ctx = el.get_context("2d").ok().flatten().and_then(|c| c.dyn_into().ok());
        Surface { el: el.clone(), ctx, want: c.clone(), px: (0, 0), stale: true }
    }

    pub fn update(&mut self, c: &Canvas) -> bool {
        if self.want.w != c.w || self.want.h != c.h {
            let _ = self.el.unchecked_ref::<w::HtmlElement>().style().set_property("aspect-ratio", &format!("{} / {}", c.w, c.h));
            self.px = (0, 0);
        } else if Rc::ptr_eq(&self.want.ops, &c.ops) || self.want.ops == c.ops {
            return false;
        }
        self.want = c.clone();
        self.stale = true;
        true
    }

    pub fn resized(&mut self) {
        self.px = (0, 0);
        self.stale = true;
    }
    pub fn is_new(&self) -> bool {
        self.px == (0, 0)
    }
    pub fn paint(&mut self, pal: &Palette) {
        if !self.stale {
            return;
        }
        let Some(ctx) = &self.ctx else { return };
        if self.px == (0, 0) {
            let dpr = js::win().device_pixel_ratio().clamp(1.0, 3.0);
            let (cw, ch) = (f64::from(self.el.client_width()), f64::from(self.el.client_height()));
            if cw < 1.0 || ch < 1.0 {
                return;
            }
            self.px = ((cw * dpr).round() as u32, (ch * dpr).round() as u32);
            self.el.set_width(self.px.0);
            self.el.set_height(self.px.1);
        }
        self.stale = false;
        let k = f64::from(self.px.0) / f64::from(self.want.w);
        let _ = ctx.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        ctx.clear_rect(0.0, 0.0, f64::from(self.px.0), f64::from(self.px.1));
        let _ = ctx.set_transform(k, 0.0, 0.0, k, 0.0, 0.0);
        ctx.set_line_cap("round");
        ctx.set_line_join("round");
        for op in self.want.ops.iter() {
            step(ctx, pal, op);
        }
    }
}

type PathCache = HashMap<usize, (Rc<str>, w::Path2d)>;
type ImageCache = HashMap<usize, (Rc<Vec<u8>>, w::HtmlCanvasElement)>;

thread_local! {

    static PATHS: RefCell<PathCache> = RefCell::default();
    static IMAGES: RefCell<ImageCache> = RefCell::default();
    static WASH: RefCell<Option<w::HtmlCanvasElement>> = const { RefCell::new(None) };
}

fn path(d: &Rc<str>) -> Option<w::Path2d> {
    PATHS.with_borrow_mut(|m| {
        if m.len() > 600 {
            m.clear();
        }
        let key = Rc::as_ptr(d).cast::<u8>() as usize;
        if let Some((_, p)) = m.get(&key) {
            return Some(p.clone());
        }
        let p = w::Path2d::new_with_path_string(d).ok()?;
        m.insert(key, (d.clone(), p.clone()));
        Some(p)
    })
}

fn image(img: &crate::app::Image) -> Option<w::HtmlCanvasElement> {
    IMAGES.with_borrow_mut(|m| {
        let key = Rc::as_ptr(&img.rgba) as usize;
        if let Some((_, c)) = m.get(&key) {
            return Some(c.clone());
        }
        if m.len() > 6 {
            m.clear();
        }
        let c: w::HtmlCanvasElement = js::doc().create_element("canvas").ok()?.dyn_into().ok()?;
        c.set_width(img.w);
        c.set_height(img.h);
        let ctx: w::CanvasRenderingContext2d = c.get_context("2d").ok()??.dyn_into().ok()?;
        let data = w::ImageData::new_with_u8_clamped_array_and_sh(Clamped(&img.rgba[..]), img.w, img.h).ok()?;
        ctx.put_image_data(&data, 0.0, 0.0).ok()?;
        m.insert(key, (img.rgba.clone(), c.clone()));
        Some(c)
    })
}

fn wash(dots: &[u8], n: u32, color: &str) -> Option<w::HtmlCanvasElement> {
    let c = WASH.with_borrow_mut(|c| {
        if c.is_none() {
            *c = js::doc().create_element("canvas").ok()?.dyn_into().ok();
        }
        c.clone()
    })?;
    if c.width() != n {
        c.set_width(n);
        c.set_height(n);
    }
    let ctx: w::CanvasRenderingContext2d = c.get_context("2d").ok()??.dyn_into().ok()?;
    let mut rgba = vec![0; dots.len() * 4];
    dots.iter().zip(rgba.chunks_exact_mut(4)).for_each(|(a, p)| p[3] = *a);
    let data = w::ImageData::new_with_u8_clamped_array_and_sh(Clamped(&rgba[..]), n, n).ok()?;
    ctx.set_global_composite_operation("source-over").ok()?;
    ctx.put_image_data(&data, 0.0, 0.0).ok()?;
    ctx.set_global_composite_operation("source-in").ok()?;
    ctx.set_fill_style_str(color);
    ctx.fill_rect(0.0, 0.0, f64::from(n), f64::from(n));
    Some(c)
}

fn line(ctx: &w::CanvasRenderingContext2d, pts: &[Pt]) {
    ctx.begin_path();
    let Some(p) = pts.first() else { return };
    ctx.move_to(f64::from(p[0]), f64::from(p[1]));
    if pts.len() == 1 {
        ctx.line_to(f64::from(p[0]) + 0.01, f64::from(p[1]));
    }
    for p in &pts[1..] {
        ctx.line_to(f64::from(p[0]), f64::from(p[1]));
    }
}

fn place(ctx: &w::CanvasRenderingContext2d, at: &Xf) {
    let _ = ctx.transform(f64::from(at.sx), 0.0, 0.0, f64::from(at.sy), f64::from(at.tx), f64::from(at.ty));
}

fn step(ctx: &w::CanvasRenderingContext2d, pal: &Palette, op: &Draw) {
    ctx.save();
    match op {
        Draw::Path { d, at, fill, stroke, alpha } => {
            ctx.set_global_alpha(f64::from(*alpha));
            if let Some(p) = path(d) {
                place(ctx, at);
                if let Some(f) = fill {
                    ctx.set_fill_style_str(&pal.ink(*f));
                    ctx.fill_with_path_2d(&p);
                }
                if let Some((i, width)) = stroke {
                    ctx.set_stroke_style_str(&pal.ink(*i));
                    ctx.set_line_width(f64::from(*width / at.sx.abs()));
                    ctx.stroke_with_path(&p);
                }
            }
        }
        Draw::Reveal { outline, median, at, ink, part } => {
            if let Some(p) = path(outline) {
                place(ctx, at);
                if *part >= 1.0 {
                    ctx.set_fill_style_str(&pal.ink(*ink));
                    ctx.fill_with_path_2d(&p);
                } else if *part > 0.0 {
                    ctx.clip_with_path_2d(&p);
                    ctx.set_stroke_style_str(&pal.ink(*ink));
                    ctx.set_line_width(200.0);
                    line(ctx, &first_part(median, *part));
                    ctx.stroke();
                }
            }
        }
        Draw::Line { pts, ink, width, alpha, dash } => {
            ctx.set_global_alpha(f64::from(*alpha));
            ctx.set_stroke_style_str(&pal.ink(*ink));
            ctx.set_line_width(f64::from(*width));
            if let Some((on, off)) = dash {
                let _ = ctx.set_line_dash(&js_sys::Array::of2(&JsValue::from(*on), &JsValue::from(*off)));
            }
            line(ctx, pts);
            ctx.stroke();
        }
        Draw::Shape { pts, ink, alpha } => {
            ctx.set_global_alpha(f64::from(*alpha));
            ctx.set_fill_style_str(&pal.ink(*ink));
            line(ctx, pts);
            ctx.close_path();
            ctx.fill();
        }
        Draw::Dot { at, r, ink, alpha } => {
            ctx.set_global_alpha(f64::from(*alpha));
            ctx.set_fill_style_str(&pal.ink(*ink));
            ctx.begin_path();
            let _ = ctx.arc(f64::from(at[0]), f64::from(at[1]), f64::from(*r), 0.0, std::f64::consts::TAU);
            ctx.fill();
        }
        Draw::Text { at, text, size, ink, font, align, alpha } => {
            ctx.set_global_alpha(f64::from(*alpha));
            ctx.set_fill_style_str(&pal.ink(*ink));
            ctx.set_font(&format!("{size}px {}", pal.font(*font)));
            ctx.set_text_align(match align {
                Align::Left => "left",
                Align::Center => "center",
                Align::Right => "right",
            });
            ctx.set_text_baseline("middle");
            let _ = ctx.fill_text(text, f64::from(at[0]), f64::from(at[1]));
        }
        Draw::Wash { dots, n, at: [x, y, w, h], ink, alpha } => {
            ctx.set_global_alpha(f64::from(*alpha));
            if let Some(c) = wash(dots, *n, &pal.ink(*ink)) {
                let _ =
                    ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&c, f64::from(*x), f64::from(*y), f64::from(*w), f64::from(*h));
            }
        }
        Draw::Image { img, at: [x, y, w, h], alpha } => {
            ctx.set_global_alpha(f64::from(*alpha));
            if let Some(c) = image(img) {
                let _ =
                    ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&c, f64::from(*x), f64::from(*y), f64::from(*w), f64::from(*h));
            }
        }
    }
    ctx.restore();
}

fn first_part(pts: &[Pt], part: f32) -> Vec<Pt> {
    let d = |a: Pt, b: Pt| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let all: f32 = pts.windows(2).map(|w| d(w[0], w[1])).sum();
    let mut left = all * part;
    let mut out = vec![];
    for w in pts.windows(2) {
        out.push(w[0]);
        let l = d(w[0], w[1]);
        if l >= left {
            let k = if l > 0.0 { left / l } else { 0.0 };
            out.push([w[0][0] + (w[1][0] - w[0][0]) * k, w[0][1] + (w[1][1] - w[0][1]) * k]);
            return out;
        }
        left -= l;
    }
    out.extend(pts.last());
    out
}
