use crate::node::Str;
use std::rc::Rc;
use ts_packs::Role;

pub type Pt = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Fg,
    Muted,
    Faint,

    Line,
    Surface,
    Accent,
    Ok,
    Bad,
    Warn,

    Grid,

    Field,
    Role(Role),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Font {
    Ui,
    Zh,

    Named(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf {
    pub sx: f32,
    pub sy: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Xf {
    pub const ID: Xf = Xf { sx: 1.0, sy: 1.0, tx: 0.0, ty: 0.0 };

    pub fn glyph(x: f32, y: f32, size: f32) -> Xf {
        let s = size / 1024.0;
        Xf { sx: s, sy: -s, tx: x, ty: y + 900.0 * s }
    }
    pub fn apply(&self, p: Pt) -> Pt {
        [p[0] * self.sx + self.tx, p[1] * self.sy + self.ty]
    }
    pub fn invert(&self, p: Pt) -> Pt {
        [(p[0] - self.tx) / self.sx, (p[1] - self.ty) / self.sy]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Path { d: Rc<str>, at: Xf, fill: Option<Ink>, stroke: Option<(Ink, f32)>, alpha: f32 },

    Reveal { outline: Rc<str>, median: Rc<[Pt]>, at: Xf, ink: Ink, part: f32 },
    Line { pts: Rc<[Pt]>, ink: Ink, width: f32, alpha: f32, dash: Option<(f32, f32)> },

    Shape { pts: Rc<[Pt]>, ink: Ink, alpha: f32 },
    Dot { at: Pt, r: f32, ink: Ink, alpha: f32 },
    Text { at: Pt, text: Str, size: f32, ink: Ink, font: Font, align: Align, alpha: f32 },

    Image { img: crate::app::Image, at: [f32; 4], alpha: f32 },

    Wash { dots: Rc<Vec<u8>>, n: u32, at: [f32; 4], ink: Ink, alpha: f32 },
}

impl Draw {
    pub fn path(d: impl Into<Rc<str>>, at: Xf, fill: Ink) -> Draw {
        Draw::Path { d: d.into(), at, fill: Some(fill), stroke: None, alpha: 1.0 }
    }
    pub fn line(pts: impl Into<Rc<[Pt]>>, ink: Ink, width: f32) -> Draw {
        Draw::Line { pts: pts.into(), ink, width, alpha: 1.0, dash: None }
    }
    pub fn dashed(pts: impl Into<Rc<[Pt]>>, ink: Ink, width: f32, on: f32, off: f32) -> Draw {
        Draw::Line { pts: pts.into(), ink, width, alpha: 1.0, dash: Some((on, off)) }
    }
    pub fn shape(pts: impl Into<Rc<[Pt]>>, ink: Ink) -> Draw {
        Draw::Shape { pts: pts.into(), ink, alpha: 1.0 }
    }
    pub fn dot(at: Pt, r: f32, ink: Ink) -> Draw {
        Draw::Dot { at, r, ink, alpha: 1.0 }
    }
    pub fn text(at: Pt, text: impl Into<Str>, size: f32, ink: Ink) -> Draw {
        Draw::Text { at, text: text.into(), size, ink, font: Font::Ui, align: Align::Center, alpha: 1.0 }
    }

    pub fn alpha(mut self, a: f32) -> Draw {
        match &mut self {
            Draw::Path { alpha, .. }
            | Draw::Line { alpha, .. }
            | Draw::Shape { alpha, .. }
            | Draw::Dot { alpha, .. }
            | Draw::Text { alpha, .. }
            | Draw::Image { alpha, .. }
            | Draw::Wash { alpha, .. } => *alpha = a,
            Draw::Reveal { .. } => {}
        }
        self
    }
    pub fn font(mut self, f: Font) -> Draw {
        if let Draw::Text { font, .. } = &mut self {
            *font = f;
        }
        self
    }
    pub fn align(mut self, a: Align) -> Draw {
        if let Draw::Text { align, .. } = &mut self {
            *align = a;
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    pub w: f32,
    pub h: f32,
    pub ops: Rc<Vec<Draw>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_box_flips_y() {
        let x = Xf::glyph(0.0, 0.0, 1024.0);
        assert_eq!(x.apply([0.0, 900.0]), [0.0, 0.0]);
        assert_eq!(x.apply([1024.0, -124.0]), [1024.0, 1024.0]);
        let p = x.invert(x.apply([300.0, 200.0]));
        assert!((p[0] - 300.0).abs() < 0.01 && (p[1] - 200.0).abs() < 0.01);
    }
}
