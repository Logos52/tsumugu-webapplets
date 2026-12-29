use crate::pad::{Glyph, Pad, SIDE, full, grid};
use ts_core::prelude::*;
use ts_ink::brush::Style;
use ts_ink::grid::GridKind;
use ts_ink::{geom, path};

pub const CSS: &str = include_str!("brushwork.css");
pub const HOW: &str = "Slow makes a thick line, fast a thin one. With a pen, press harder for a thicker line.";

const STEPS: usize = 48;
const COME: f64 = 300.0;
const LEAVE: f64 = 340.0;

pub fn style(size: f32) -> Style {
    Style { size, thinning: 0.8, smoothing: 0.5, taper_start: 12.0, taper_end: 12.0, lift: 260.0, pace: 1.15 / size }
}

pub fn pad() -> Pad {
    let mut pad = Pad::default();
    pad.style = style(78.0);
    pad
}

#[derive(Clone, Debug, PartialEq)]
struct Way {
    pts: Vec<Pt>,
    wide: Vec<f32>,
    until: Vec<f32>,
    lasts: f64,
}

impl Way {
    fn of(g: &Glyph, i: usize) -> Way {
        let pts = geom::resample(g.median(i), STEPS + 1);
        let shape: Vec<Vec<Pt>> = path::flatten(&g.data.strokes[i], 2.0);
        let edge = |p: Pt| {
            let round = |poly: &Vec<Pt>| {
                let closing = poly.first().zip(poly.last()).map_or(f32::INFINITY, |(a, b)| geom::segment_distance(p, *a, *b));
                geom::polyline_distance(p, poly).min(closing)
            };
            if geom::in_polygons(p, &shape) { shape.iter().map(round).fold(f32::INFINITY, f32::min) } else { 0.0 }
        };
        let raw: Vec<f32> = pts.iter().map(|p| edge(*p).clamp(0.0, 90.0)).collect();
        let near = |k: usize| raw[k.min(STEPS)];
        let wide: Vec<f32> = (0..=STEPS).map(|k| (near(k.saturating_sub(1)) + 2.0 * near(k) + near(k + 1)) / 4.0).collect();
        let most = wide.iter().copied().fold(1.0, f32::max);
        let mut sum = 0.0;
        let mut until = vec![0.0];
        for w in &wide[1..] {
            sum += 0.5 + w / most;
            until.push(sum);
        }
        until.iter_mut().for_each(|u| *u /= sum);
        Way { pts, wide, until, lasts: 460.0 + f64::from(g.length(i)) * 1.5 }
    }

    fn share(&self, time: f32) -> f32 {
        let k = self.until.partition_point(|u| *u < time).clamp(1, STEPS);
        let (a, b) = (self.until[k - 1], self.until[k]);
        let part = if b > a { ((time - a) / (b - a)).clamp(0.0, 1.0) } else { 1.0 };
        (k as f32 - 1.0 + part) / STEPS as f32
    }

    fn at(&self, share: f32) -> (Pt, f32) {
        let x = share.clamp(0.0, 1.0) * STEPS as f32;
        let k = (x as usize).min(STEPS - 1);
        let part = x - k as f32;
        (geom::lerp(self.pts[k], self.pts[k + 1], part), self.wide[k] + (self.wide[k + 1] - self.wide[k]) * part)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Brush {
    pub glyph: Rc<Glyph>,
    ways: Vec<Way>,
    pub stroke: usize,
    since: Option<f64>,
}

impl Brush {
    pub fn new(glyph: Rc<Glyph>) -> Brush {
        let ways = (0..glyph.count()).map(|i| Way::of(&glyph, i)).collect();
        Brush { glyph, ways, stroke: 0, since: None }
    }

    pub fn play(&mut self, stroke: usize, now: f64, still: bool) {
        self.stroke = stroke;
        self.since = (stroke < self.ways.len() && !still).then_some(now);
    }
    pub fn stop(&mut self) {
        self.since = None;
    }
    pub fn playing(&self) -> bool {
        self.since.is_some()
    }
    pub fn tick(&mut self, now: f64) {
        let lasts = self.ways.get(self.stroke).map_or(0.0, |w| COME + w.lasts + LEAVE);
        if self.since.is_some_and(|t| now - t >= lasts) {
            self.since = None;
        }
    }

    pub fn pressing(&self, share: f32) -> f32 {
        self.ways.get(self.stroke).map_or(0.0, |w| w.at(share).1)
    }

    pub fn draw(&self, now: f64) -> Vec<Draw> {
        let (g, at) = (&self.glyph, full());
        let mut ops = grid(GridKind::Tian, 0.0, 0.0, SIDE);
        ops.extend(g.strokes(self.stroke + 1..g.count(), at, Ink::Line));
        ops.extend(g.strokes(0..self.stroke, at, Ink::Fg));
        let Some(way) = self.ways.get(self.stroke) else { return ops };
        let Some(t) = self.since.map(|s| (now - s).max(0.0)) else {
            ops.push(g.stroke(self.stroke, at, Ink::Accent));
            return ops;
        };
        ops.push(g.stroke(self.stroke, at, Ink::Line));
        let smooth = |k: f64| (k * k * (3.0 - 2.0 * k)) as f32;
        let (share, above) = if t < COME {
            (0.0, 1.0 - smooth(t / COME))
        } else if t < COME + way.lasts {
            (way.share(((t - COME) / way.lasts) as f32), 0.0)
        } else {
            (1.0, smooth(((t - COME - way.lasts) / LEAVE).min(1.0)))
        };
        if share > 0.0 {
            ops.push(g.part(self.stroke, share, at, Ink::Accent));
        }
        let (p, wide) = way.at(share);
        ops.extend(brush(at.apply(p), wide * (1.0 - above), above));
        ops
    }

    pub fn view<M>(&self, vx: &Vx, label: impl Into<Str>) -> Node<M> {
        div().class("pad model").kid(canvas(SIDE, SIDE, self.draw(vx.now)).role("img").aria(label))
    }
}

pub fn brush(tip: Pt, wide: f32, above: f32) -> Vec<Draw> {
    let up = geom::unit([0.40, -0.92]);
    let side = [-up[1], up[0]];
    let tip = geom::add(tip, geom::scale([0.55, -0.83], above * 120.0));
    let long = 182.0 - wide * 1.1;
    let belly = 36.0 + wide * 0.32;
    let on = |along: f32, across: f32| geom::add(tip, geom::add(geom::scale(up, along), geom::scale(side, across)));
    let half = |s: f32| {
        let foot = 3.0 + wide * 0.42;
        if s < 0.42 {
            let k = s / 0.42;
            foot + (belly - foot) * (k * (2.0 - k))
        } else {
            let k = (s - 0.42) / 0.58;
            belly + (25.0 - belly) * k * k
        }
    };
    let sides = |sign: f32| (0..=12).map(move |k| k as f32 / 12.0).map(move |s| (s, sign));
    let mut hair: Vec<Pt> = sides(1.0).map(|(s, sign)| on(s * long, half(s) * sign)).collect();
    hair.extend(sides(-1.0).rev().map(|(s, sign)| on(s * long, half(s) * sign)));
    let band = |from: f32, to: f32, w: f32| vec![on(from, w), on(to, w), on(to, -w), on(from, -w)];
    let mut out = vec![];
    if above > 0.0 {
        out.push(
            Draw::dot(geom::sub(tip, geom::scale([0.55, -0.83], above * 120.0)), 14.0, Ink::Accent).alpha(0.35 * (1.0 - above) + 0.15),
        );
    }
    out.push(Draw::shape(band(long + 26.0, long + 420.0, 17.0), Ink::Faint));
    out.push(Draw::shape(band(long - 2.0, long + 40.0, 27.0), Ink::Muted));
    out.push(Draw::shape(hair, Ink::Fg).alpha(0.88));
    out
}
