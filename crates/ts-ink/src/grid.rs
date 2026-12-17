//! Lines of the practice grids.

use serde::{Deserialize, Serialize};

use crate::Pt;

/// The practice grids used in Taiwan workbooks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridKind {
    /// 田字格: a centre cross.
    #[default]
    Tian,
    /// 米字格: a centre cross and both diagonals.
    Mi,
    /// 九宮格: three columns and three rows.
    Jiu,
    /// A box without inner lines.
    Blank,
}

impl GridKind {
    /// Every kind, in the order for a menu.
    pub const ALL: [GridKind; 4] = [Self::Tian, Self::Mi, Self::Jiu, Self::Blank];

    /// The Chinese name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tian => "田字格",
            Self::Mi => "米字格",
            Self::Jiu => "九宮格",
            Self::Blank => "空白格",
        }
    }
}

/// How strongly a line should be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// The border of the box.
    Main,
    /// A line inside the box, usually drawn thin or dashed.
    Guide,
}

/// One straight line of a grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub a: Pt,
    pub b: Pt,
    pub weight: Weight,
}

/// The lines of a grid in a square from `[0, 0]` to `[size, size]`. The four border lines come first.
pub fn lines(kind: GridKind, size: f32) -> Vec<Line> {
    let s = size;
    let main = |a, b| Line { a, b, weight: Weight::Main };
    let guide = |a, b| Line { a, b, weight: Weight::Guide };
    let mut out = vec![main([0.0, 0.0], [s, 0.0]), main([s, 0.0], [s, s]), main([s, s], [0.0, s]), main([0.0, s], [0.0, 0.0])];
    let mut cross = |at: f32| {
        out.push(guide([at, 0.0], [at, s]));
        out.push(guide([0.0, at], [s, at]));
    };
    match kind {
        GridKind::Tian => cross(s / 2.0),
        GridKind::Mi => {
            cross(s / 2.0);
            out.push(guide([0.0, 0.0], [s, s]));
            out.push(guide([s, 0.0], [0.0, s]));
        }
        GridKind::Jiu => {
            cross(s / 3.0);
            cross(s * 2.0 / 3.0);
        }
        GridKind::Blank => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_grid_has_its_lines() {
        let guides = |k| lines(k, 90.0).into_iter().filter(|l| l.weight == Weight::Guide).collect::<Vec<_>>();
        assert_eq!(GridKind::ALL.map(|k| guides(k).len()), [2, 4, 4, 0]);
        assert_eq!(guides(GridKind::Tian)[0].a, [45.0, 0.0]);
        assert_eq!(guides(GridKind::Mi)[3].b, [0.0, 90.0]);
        assert_eq!(guides(GridKind::Jiu)[2].a, [60.0, 0.0]);
        for k in GridKind::ALL {
            let all = lines(k, 90.0);
            assert_eq!(all.iter().filter(|l| l.weight == Weight::Main).count(), 4);
            let inside = |p: Pt| p.iter().all(|v| (0.0..=90.0).contains(v));
            assert!(all.iter().all(|l| inside(l.a) && inside(l.b)));
        }
    }
}
