//! The boss: one large character, cut into as many cells as the level has questions.

use ts_kit::prelude::*;

/// Characters that are a word by themselves, for things everybody knows.
const NAMES: [&str; 12] = ["虎", "山", "火", "馬", "雪", "蛇", "海", "牛", "風", "樹", "雲", "星"];

/// The boss of a level. A character that the level asks about is passed over.
pub fn of_level(env: &Env, level: usize, asked: &[String]) -> String {
    let free = |c: &&str| env.lex.get(c).is_some() && !asked.iter().any(|w| w.contains(*c));
    let from = level.saturating_sub(1);
    (0..NAMES.len()).map(|i| NAMES[(from + i) % NAMES.len()]).find(free).unwrap_or(NAMES[0]).to_string()
}

/// Left, top, width and height of each cell, in parts of the whole square. The rows can have
/// different numbers of cells, so any number of cells covers the square without a gap.
pub fn cells(n: usize) -> Vec<[f32; 4]> {
    let rows = (n as f32).sqrt().round().max(1.0) as usize;
    let mut out = Vec::new();
    for r in 0..rows {
        let in_row = n / rows + usize::from(r < n % rows);
        for c in 0..in_row {
            out.push([c as f32 / in_row as f32, r as f32 / rows as f32, 1.0 / in_row as f32, 1.0 / rows as f32]);
        }
    }
    out
}

/// The character with the cells it still has. `order` says which cell goes first, `lost` how
/// many are gone, and `struck` that the last of them goes now.
pub fn view<M>(vx: &Vx, c: &str, order: &[usize], lost: usize, struck: bool) -> Node<M> {
    let n = order.len();
    let en = vx.env.lex.get(c).map(|e| e.en.clone()).unwrap_or_default();
    let cell = |(i, [x, y, w, h]): (usize, [f32; 4])| {
        let gone = order.iter().take(lost).any(|o| *o == i);
        let now = struck && lost > 0 && order[lost - 1] == i;
        div()
            .class("part")
            .class_if(gone, if now { "falls" } else { "gone" })
            .style(format!("--x:{x:.4};--y:{y:.4};--w:{w:.4};--h:{h:.4}"))
            .kid(span().class("whole").zh().text(c.to_string()))
    };
    div()
        .class("boss")
        .class_if(struck, "struck")
        .id("boss")
        .role("img")
        .aria(format!("The boss, {en}. {} of {n} cells left.", n - lost))
        .kid(div().class("board").hidden_from_readers().kids(cells(n).into_iter().enumerate().map(cell)))
}
