//! What a right and a wrong answer sound and look like. The same in every applet, so a
//! learner knows the result before reading it.

use ts_core::prelude::*;

/// A right answer. `at` is the id of the element that was right; `streak` counts right
/// answers in a row, this one included.
pub fn right<M: 'static>(cx: &mut Cx<M>, at: &str, streak: u32) {
    cx.sfx(if streak >= 2 { Sfx::Combo(streak.min(12) as u8) } else { Sfx::Right });
    cx.buzz(12);
    cx.fx(Fx::Pop { at: at.into() });
    cx.fx(Fx::Burst { at: at.into(), ink: if streak >= 5 { Ink::Warn } else { Ink::Ok } });
    if streak == 3 || streak >= 5 && streak.is_multiple_of(5) {
        cx.fx(Fx::Float { at: at.into(), text: format!("{streak} in a row"), ink: Ink::Ok });
    }
}

/// A wrong answer.
pub fn wrong<M: 'static>(cx: &mut Cx<M>, at: &str) {
    cx.sfx(Sfx::Wrong);
    cx.buzz(45);
    cx.fx(Fx::Shake { at: at.into() });
}

/// Right in the end, after a mistake or a hint: quieter than [`right`].
pub fn half<M: 'static>(cx: &mut Cx<M>, at: &str) {
    cx.sfx(Sfx::Pick);
    cx.fx(Fx::Pop { at: at.into() });
}

/// The end of a round.
pub fn finish<M: 'static>(cx: &mut Cx<M>, share: f32) {
    cx.sfx(if share >= 0.6 { Sfx::Finish } else { Sfx::Level });
}

/// The mark a Taiwanese teacher stamps on homework for this share of right answers, and
/// what it means.
pub fn grade(share: f32) -> (&'static str, &'static str) {
    match share {
        s if s >= 0.95 => ("甲上", "excellent"),
        s if s >= 0.8 => ("甲", "very good"),
        s if s >= 0.6 => ("乙上", "good"),
        _ => ("加油", "keep going"),
    }
}
