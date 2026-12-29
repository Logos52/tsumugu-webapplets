use ts_kit::packs::CharInfo;

pub type Area = [f32; 4];
const WHOLE: Area = [0.0, 0.0, 1.0, 1.0];
const STEM: &str = "亻氵扌忄犭飠糹阝";
const ROOF: &str = "艹宀罒";

pub fn way(c: &CharInfo) -> char {
    c.ids.chars().next().unwrap_or('⿰')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Left,
    Right,
    Top,
    Bottom,
    Middle,
    Outside,
    Inside,
}

impl Spot {
    pub fn name(self) -> &'static str {
        match self {
            Spot::Left => "Left",
            Spot::Right => "Right",
            Spot::Top => "Top",
            Spot::Bottom => "Bottom",
            Spot::Middle => "Middle",
            Spot::Outside => "Outside",
            Spot::Inside => "Inside",
        }
    }
    pub fn takes(self, other: Spot) -> bool {
        self == other || self == Spot::Middle && matches!(other, Spot::Right | Spot::Bottom)
    }
}

pub fn spots(way: char) -> &'static [Spot] {
    match way {
        '⿰' => &[Spot::Left, Spot::Right],
        '⿱' => &[Spot::Top, Spot::Bottom],
        '⿲' => &[Spot::Left, Spot::Middle, Spot::Right],
        '⿳' => &[Spot::Top, Spot::Middle, Spot::Bottom],
        _ => &[Spot::Outside, Spot::Inside],
    }
}

fn inside(way: char, around: Option<&str>) -> Area {
    match (around, way) {
        (Some("門"), _) => [0.23, 0.42, 0.77, 1.0],
        (Some("囗"), _) => [0.14, 0.12, 0.86, 0.88],
        (Some("辶"), _) => [0.28, -0.02, 1.02, 0.80],
        (Some("走"), _) => [0.55, 0.0, 1.0, 0.64],
        (Some("广"), _) => [0.18, 0.24, 1.0, 1.0],
        (Some("疒"), _) => [0.28, 0.28, 1.0, 1.0],
        (Some("尸"), _) => [0.20, 0.30, 1.0, 1.0],
        (Some("戶"), _) => [0.22, 0.54, 1.0, 1.0],
        (Some("气"), _) => [0.02, 0.40, 0.70, 1.0],
        (_, '⿵') => [0.23, 0.42, 0.77, 1.0],
        (_, '⿺') => [0.32, 0.0, 1.0, 0.76],
        (_, '⿸') => [0.24, 0.28, 1.0, 1.0],
        (_, '⿹') => [0.0, 0.38, 0.72, 1.0],
        _ => [0.18, 0.18, 0.82, 0.82],
    }
}

pub fn cells(way: char, parts: &[Option<&str>]) -> Vec<Area> {
    let at = |i: usize| parts.get(i).copied().flatten();
    let is = |i: usize, set: &str| at(i).is_some_and(|c| set.contains(c));
    match way {
        '⿰' => {
            let x = match () {
                _ if is(1, "刂") => 0.68,
                _ if is(0, STEM) => 0.38,
                _ => 0.44,
            };
            vec![[0.0, 0.0, x, 1.0], [x, 0.0, 1.0, 1.0]]
        }
        '⿱' => {
            let y = match () {
                _ if is(0, ROOF) => 0.34,
                _ if is(1, "灬") => 0.72,
                _ if is(1, "心皿") => 0.58,
                _ if is(0, "竹雨穴") => 0.42,
                _ => 0.48,
            };
            vec![[0.0, 0.0, 1.0, y], [0.0, y, 1.0, 1.0]]
        }
        '⿲' => {
            let (a, b) = if is(0, STEM) { (0.32, 0.68) } else { (0.34, 0.66) };
            vec![[0.0, 0.0, a, 1.0], [a, 0.0, b, 1.0], [b, 0.0, 1.0, 1.0]]
        }
        '⿳' => vec![[0.0, 0.0, 1.0, 0.32], [0.0, 0.32, 1.0, 0.62], [0.0, 0.62, 1.0, 1.0]],
        _ => vec![WHOLE, inside(way, at(0))],
    }
}

pub fn ink(way: char, spot: usize, part: &str, cell: Area) -> Area {
    let [x0, y0, x1, y1] = cell;
    match way {
        '⿰' | '⿲' if STEM.contains(part) => [x0, y0, x0 + 1.0, y1],
        '⿰' | '⿲' if part == "刂" => [(x0 + x1) / 2.0 - 0.80, y0, (x0 + x1) / 2.0 + 0.20, y1],
        '⿱' | '⿳' if ROOF.contains(part) => [x0, y0, x1, y0 + 1.0],
        '⿱' | '⿳' if part == "灬" => [x0, y1 - 1.0, x1, y1],
        '⿰' | '⿲' if "口日土".contains(part) => [x0, y0 + 0.14, x1, y1 - 0.18],
        '⿰' | '⿱' | '⿲' | '⿳' => [x0 - 0.02, y0 - 0.02, x1 + 0.02, y1 + 0.02],
        _ if spot == 0 && part == "走" => [0.0, 0.0, 0.64, 1.0],
        _ => cell,
    }
}
