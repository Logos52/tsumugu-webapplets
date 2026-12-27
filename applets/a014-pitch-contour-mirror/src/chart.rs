use ts_kit::audio::contour;
use ts_kit::audio::pitch::Contour;
use ts_kit::prelude::*;

const HALF: f32 = 7.0;
const GRID: usize = 50;
const UNVOICED_END: f32 = 0.12;

pub fn from_tones(tones: &[u8]) -> Contour {
    let parts = contour::word(tones);
    Contour {
        gaps: parts.iter().skip(1).map(|s| [s.start, s.start]).collect(),
        pts: parts.into_iter().flat_map(|s| s.pts).map(|[x, y]| [x, (y - 3.0) * 2.5]).collect(),
        ..Contour::default()
    }
}

pub fn parts(c: &Contour) -> Vec<Vec<Pt>> {
    let mut out: Vec<Vec<Pt>> = Vec::new();
    let split = |a: f32, b: f32| c.gaps.iter().any(|g| (g[0] - a).abs() < 1e-3 && (g[1] - b).abs() < 1e-3);
    for p in &c.pts {
        match out.last_mut() {
            Some(l) if !split(l[l.len() - 1][0], p[0]) => l.push(*p),
            _ => out.push(vec![*p]),
        }
    }
    out
}

pub fn smooth(mut c: Contour) -> Contour {
    for _ in 0..3 {
        let soft = |l: Vec<Pt>| -> Vec<Pt> {
            let y = |i: usize| l[i.min(l.len() - 1)][1];
            (0..l.len()).map(|i| [l[i][0], (y(i.saturating_sub(1)) + 2.0 * y(i) + y(i + 1)) / 4.0]).collect()
        };
        c.pts = parts(&c).into_iter().flat_map(soft).collect();
    }
    c
}

pub fn at_its_height(mut c: Contour, middle: f32) -> Contour {
    let by = 12.0 * (c.median_hz / 100.0).log2() - middle;
    c.pts.iter_mut().for_each(|p| p[1] += by);
    c
}

pub fn to_the_end(mut c: Contour, end: f32) -> Contour {
    let seconds = end - c.start;
    if seconds < c.seconds + UNVOICED_END {
        return c;
    }
    let by = c.seconds / seconds;
    c.pts.iter_mut().for_each(|p| p[0] *= by);
    c.gaps.iter_mut().for_each(|g| *g = [g[0] * by, g[1] * by]);
    c.gaps.push([by, 1.0]);
    c.seconds = seconds;
    c
}

fn height(c: &Contour, x: f32) -> Option<f32> {
    let near = |a: &&Pt, b: &&Pt| (a[0] - x).abs().total_cmp(&(b[0] - x).abs());
    c.pts.iter().min_by(near).map(|p| p[1])
}

fn sounds_at(c: &Contour, x: f32) -> bool {
    !c.gaps.iter().any(|g| x > g[0] && (x < g[1] || g[1] == 1.0))
}

pub fn beside(mut yours: Contour, word: &Contour) -> Contour {
    let at = (0..GRID).map(|i| i as f32 / (GRID - 1) as f32).filter(|x| sounds_at(&yours, *x) && sounds_at(word, *x));
    let off: Vec<f32> = at.filter_map(|x| Some(height(word, x)? - height(&yours, x)?)).collect();
    let by = off.iter().sum::<f32>() / off.len().max(1) as f32;
    yours.pts.iter_mut().for_each(|p| p[1] += by);
    yours
}

pub fn view<M>(tones: &[u8], word: &Contour, yours: Option<&Contour>, dot: Option<(bool, f32)>) -> Node<M> {
    const W: f32 = 420.0;
    const LEFT: f32 = 46.0;
    const STEP: f32 = 30.0;
    const TOP: f32 = 20.0;
    let low = TOP + 4.0 * STEP;
    let half = word.pts.iter().map(|p| p[1].abs()).fold(HALF, f32::max);
    let at = |[x, v]: Pt| [LEFT + 18.0 + x * (W - LEFT - 36.0), TOP + 2.0 * STEP - (v / half).clamp(-1.08, 1.08) * 2.0 * STEP];
    let mut ops: Vec<Draw> =
        (0..5).map(|l| Draw::line(vec![[LEFT, low - l as f32 * STEP], [W - 2.0, low - l as f32 * STEP]], Ink::Line, 1.0)).collect();
    ops.push(Draw::text([LEFT - 8.0, TOP], "high", 13.0, Ink::Muted).align(Align::Right));
    ops.push(Draw::text([LEFT - 8.0, low], "low", 13.0, Ink::Muted).align(Align::Right));
    let mut draw = |c: &Contour, ink: Ink, width: f32, alpha: f32| {
        for l in parts(c).into_iter().filter(|l| l.len() > 1) {
            ops.push(Draw::line(l.into_iter().map(at).collect::<Vec<_>>(), ink, width).alpha(alpha));
        }
    };
    draw(word, Ink::Faint, 13.0, 0.42);
    if let Some(c) = yours {
        draw(c, Ink::Accent, 4.5, 1.0);
    }
    if let Some((mine, seconds)) = dot
        && let Some(c) = if mine { yours } else { Some(word) }
        && c.seconds > 0.0
    {
        let x = (seconds - c.start) / c.seconds;
        if (0.0..=1.0).contains(&x)
            && sounds_at(c, x)
            && let Some(y) = height(c, x)
        {
            ops.push(Draw::dot(at([x, y]), 10.0, Ink::Surface));
            ops.push(Draw::dot(at([x, y]), 7.0, if mine { Ink::Accent } else { Ink::Fg }));
        }
    }
    let list: Vec<String> = tones.iter().map(|t| format!("{}, which {}", tone::name(*t), tone::does(*t))).collect();
    let also = if yours.is_some() { " The line of your voice is drawn over it." } else { "" };
    canvas(W, low + TOP, ops).class("tone-chart").id("chart").aria(format!("The line of the word: {}.{also}", list.join("; then ")))
}
