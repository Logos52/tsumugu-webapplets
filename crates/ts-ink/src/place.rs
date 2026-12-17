//! Where drawn strokes sit against the lines of the practice grid.

use ts_packs::StrokeData;

use crate::geom::{cross, distance, resample, sub, unit};
use crate::grid::GridKind;
use crate::{BOX, CENTRE, Pt};

/// How far a point may be from its place, in units, measured from a grid line. 60 units are
/// about 6 percent of the box.
pub const LINE_TOLERANCE: f32 = 60.0;
/// How far the centre of a stroke may be from its place in any direction.
pub const CENTRE_TOLERANCE: f32 = 90.0;

/// The place of one stroke.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    /// Index of the stroke, counted from 0.
    pub stroke: usize,
    /// How far the centre of the drawn stroke is from the centre of the model's stroke, in
    /// units: positive is to the right and up.
    pub off: Pt,
    pub ok: bool,
    /// One English sentence for the learner.
    pub note: String,
}

struct Guide {
    name: &'static str,
    through: Pt,
    along: Pt,
    /// Words for a point that is too far on the positive and on the negative side.
    sides: [&'static str; 2],
}

impl Guide {
    /// Distance from the line, positive to the left of its direction.
    fn side(&self, p: Pt) -> f32 {
        cross(unit(self.along), sub(p, self.through))
    }
}

fn guides(kind: GridKind) -> Vec<Guide> {
    let guide = |name, through, along, sides| Guide { name, through, along, sides };
    let vertical = |name, x| guide(name, [x, CENTRE[1]], [0.0, -1.0], ["to the right", "to the left"]);
    let level = |name, y| guide(name, [CENTRE[0], y], [1.0, 0.0], ["too high", "too low"]);
    let third = BOX / 6.0;
    match kind {
        GridKind::Jiu => vec![
            vertical("the left vertical line", CENTRE[0] - third),
            vertical("the right vertical line", CENTRE[0] + third),
            level("the upper horizontal line", CENTRE[1] + third),
            level("the lower horizontal line", CENTRE[1] - third),
        ],
        // A learner can still judge by the middle of a box without lines.
        GridKind::Tian | GridKind::Blank => {
            vec![vertical("the vertical centre line", CENTRE[0]), level("the horizontal centre line", CENTRE[1])]
        }
        GridKind::Mi => vec![
            vertical("the vertical centre line", CENTRE[0]),
            level("the horizontal centre line", CENTRE[1]),
            guide("the diagonal from the lower left", CENTRE, [1.0, 1.0], ["too far to the upper left", "too far to the lower right"]),
            guide("the diagonal from the upper left", CENTRE, [1.0, -1.0], ["too far to the upper right", "too far to the lower left"]),
        ],
    }
}

/// Compares the place of each drawn stroke with the model. `strokes[i]` is the drawing of model
/// stroke `i` in glyph coordinates; leave it empty when the stroke was not drawn, and it is left
/// out of the result.
///
/// For the start, the middle and the end of a stroke, the grid line nearest to the model's
/// point is found, and the distances of the model's point and the drawn point to that line are
/// compared. The stroke is in place when these differ by at most [`LINE_TOLERANCE`] and the
/// centre is within [`CENTRE_TOLERANCE`]. The note names the largest difference.
pub fn check(strokes: &[Vec<Pt>], data: &StrokeData, kind: GridKind) -> Vec<Placement> {
    let guides = guides(kind);
    strokes
        .iter()
        .zip(&data.medians)
        .enumerate()
        .filter(|(_, (drawn, model))| !drawn.is_empty() && !model.is_empty())
        .filter(|(_, (drawn, model))| {
            let numbers = drawn.iter().chain(model.iter()).flatten();
            numbers.into_iter().all(|v| v.is_finite())
        })
        .map(|(stroke, (drawn, model))| place(stroke, drawn, model, &guides))
        .collect()
}

fn place(stroke: usize, drawn: &[Pt], model: &[Pt], guides: &[Guide]) -> Placement {
    let (u, m) = (resample(drawn, 3), resample(model, 3));
    let n = stroke + 1;
    let off = sub(u[1], m[1]);
    let mut worst: Option<(f32, String)> = None;
    for (i, part) in ["start", "middle", "end"].into_iter().enumerate() {
        let nearest = guides.iter().min_by(|a, b| a.side(m[i]).abs().total_cmp(&b.side(m[i]).abs()));
        let Some(g) = nearest else { continue };
        let d = g.side(u[i]) - g.side(m[i]);
        if d.abs() > worst.as_ref().map_or(LINE_TOLERANCE, |w| w.0) {
            let side = g.sides[usize::from(d < 0.0)];
            let much = percent(d.abs());
            let text = format!("The {part} of stroke {n} is {side} by {much} percent of the box, measured from {}.", g.name);
            worst = Some((d.abs(), text));
        }
    }
    let far = distance(u[1], m[1]);
    let note = match worst {
        Some((_, text)) => Some(text),
        None if far > CENTRE_TOLERANCE => {
            Some(format!("Stroke {n} is {} by {} percent of the box.", toward(off), percent(off[0].abs().max(off[1].abs()))))
        }
        None => None,
    };
    Placement { stroke, off, ok: note.is_none(), note: note.unwrap_or_else(|| format!("Stroke {n} is in place.")) }
}

fn percent(units: f32) -> u32 {
    (units / BOX * 100.0).round() as u32
}

fn toward(off: Pt) -> &'static str {
    if off[0].abs() >= off[1].abs() {
        if off[0] > 0.0 { "to the right" } else { "to the left" }
    } else if off[1] > 0.0 {
        "too high"
    } else {
        "too low"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 小: the 豎鉤 is on the vertical centre line.
    fn xiao() -> StrokeData {
        StrokeData {
            strokes: vec![String::new(); 3],
            medians: vec![
                vec![[475.0, 778.0], [534.0, 727.0], [530.0, 97.0], [505.0, 25.0], [359.0, 112.0]],
                vec![[237.0, 490.0], [266.0, 451.0], [267.0, 406.0], [132.0, 188.0]],
                vec![[703.0, 501.0], [851.0, 376.0], [881.0, 298.0]],
            ],
        }
    }

    fn moved(line: &[Pt], by: Pt) -> Vec<Pt> {
        line.iter().map(|p| [p[0] + by[0], p[1] + by[1]]).collect()
    }

    #[test]
    fn the_model_is_in_place_on_every_grid() {
        let d = xiao();
        for kind in GridKind::ALL {
            let all = check(&d.medians, &d, kind);
            assert_eq!(all.len(), 3);
            assert!(all.iter().all(|p| p.ok && p.off == [0.0, 0.0]));
            assert_eq!(all[1].note, "Stroke 2 is in place.");
        }
    }

    #[test]
    fn a_shifted_stroke_names_the_line() {
        let d = xiao();
        let strokes = vec![moved(&d.medians[0], [102.4, 0.0]), vec![], d.medians[2].clone()];
        let all = check(&strokes, &d, GridKind::Tian);
        assert_eq!(all.iter().map(|p| p.stroke).collect::<Vec<_>>(), vec![0, 2]);
        assert!(!all[0].ok && all[1].ok);
        assert!((all[0].off[0] - 102.4).abs() < 0.01 && all[0].off[1].abs() < 0.01);
        assert_eq!(all[0].note, "The start of stroke 1 is to the right by 10 percent of the box, measured from the vertical centre line.");
        let left = check(&[moved(&d.medians[0], [-102.4, 0.0])], &d, GridKind::Tian);
        assert!(left[0].note.contains("to the left"));
    }

    #[test]
    fn a_move_along_the_line_is_still_seen() {
        // 一 moved along the horizontal centre line keeps its distance from that line.
        let d = StrokeData { strokes: vec![String::new()], medians: vec![vec![[150.0, 388.0], [874.0, 388.0]]] };
        let p = check(&[moved(&d.medians[0], [-120.0, 0.0])], &d, GridKind::Tian);
        assert!(!p[0].ok);
        assert!(p[0].note.contains("to the left by 12 percent"), "{}", p[0].note);
        let high = check(&[moved(&d.medians[0], [0.0, 80.0])], &d, GridKind::Tian);
        assert!(high[0].note.contains("too high by 8 percent"), "{}", high[0].note);
    }

    #[test]
    fn diagonals_are_used_on_the_mi_grid() {
        // A 捺 along the diagonal from the upper left, moved to the upper right.
        let d = StrokeData { strokes: vec![String::new()], medians: vec![vec![[612.0, 288.0], [812.0, 88.0]]] };
        let p = check(&[moved(&d.medians[0], [50.0, 50.0])], &d, GridKind::Mi);
        assert!(!p[0].ok);
        assert!(p[0].note.contains("upper right by 7 percent"), "{}", p[0].note);
        assert!(p[0].note.contains("diagonal from the upper left"));
    }
}
