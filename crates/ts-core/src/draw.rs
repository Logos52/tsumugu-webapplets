//! Drawing on a canvas, described as data. An applet returns a list of drawing steps
//! from its view; the runtime repaints only when the list changes. Because it is data,
//! a test can read it.

use crate::node::Str;
use std::rc::Rc;
use ts_packs::Role;

pub type Pt = [f32; 2];

/// Colours come from the theme, so a theme change repaints the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Fg,
    Muted,
    Faint,
    /// Hairlines and grid lines.
    Line,
    Surface,
    Accent,
    Ok,
    Bad,
    Warn,
    /// The green of a practice grid.
    Grid,
    /// The red of a teacher's seal and of characters to trace.
    Seal,
    Role(Role),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Font {
    Ui,
    Zh,
    /// The regular-script model font.
    Kai,
    /// A font family registered by the applet.
    Named(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Scale, then move. `y` may be negative to flip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf {
    pub sx: f32,
    pub sy: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Xf {
    pub const ID: Xf = Xf { sx: 1.0, sy: 1.0, tx: 0.0, ty: 0.0 };
    /// Places a 1024-unit stroke glyph (y up) into a square box.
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
    /// An SVG path.
    Path {
        d: Rc<str>,
        at: Xf,
        fill: Option<Ink>,
        stroke: Option<(Ink, f32)>,
        alpha: f32,
    },
    /// Shows `part` (0 to 1) of a stroke: the outline is filled along its centre line.
    Reveal {
        outline: Rc<str>,
        median: Rc<[Pt]>,
        at: Xf,
        ink: Ink,
        part: f32,
    },
    Line {
        pts: Rc<[Pt]>,
        ink: Ink,
        width: f32,
        alpha: f32,
        dash: Option<(f32, f32)>,
    },
    /// A filled polygon.
    Shape {
        pts: Rc<[Pt]>,
        ink: Ink,
        alpha: f32,
    },
    Dot {
        at: Pt,
        r: f32,
        ink: Ink,
        alpha: f32,
    },
    Text {
        at: Pt,
        text: Str,
        size: f32,
        ink: Ink,
        font: Font,
        align: Align,
        alpha: f32,
    },
    /// A photo, drawn into the box `x, y, w, h`.
    Image {
        img: crate::app::Image,
        at: [f32; 4],
        alpha: f32,
    },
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
    /// Sets how solid the step is, 0 to 1.
    pub fn alpha(mut self, a: f32) -> Draw {
        match &mut self {
            Draw::Path { alpha, .. }
            | Draw::Line { alpha, .. }
            | Draw::Shape { alpha, .. }
            | Draw::Dot { alpha, .. }
            | Draw::Text { alpha, .. }
            | Draw::Image { alpha, .. } => *alpha = a,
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

/// A canvas in logical units. It scales to the width it is given, and pointer
/// positions on it arrive in the same logical units.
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
