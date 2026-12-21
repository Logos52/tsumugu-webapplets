use ts_core::prelude::*;

pub fn right<M: 'static>(cx: &mut Cx<M>, at: &str, streak: u32) {
    cx.sfx(if streak >= 2 { Sfx::Combo(streak.min(12) as u8) } else { Sfx::Right });
    cx.buzz(12);
    cx.fx(Fx::Pop { at: at.into() });
    cx.fx(Fx::Burst { at: at.into(), ink: if streak >= 5 { Ink::Warn } else { Ink::Ok } });
    if streak == 3 || streak >= 5 && streak.is_multiple_of(5) {
        cx.fx(Fx::Float { at: at.into(), text: format!("{streak} in a row"), ink: Ink::Ok });
    }
}

pub fn wrong<M: 'static>(cx: &mut Cx<M>, at: &str) {
    cx.sfx(Sfx::Wrong);
    cx.buzz(45);
    cx.fx(Fx::Shake { at: at.into() });
}

pub fn half<M: 'static>(cx: &mut Cx<M>, at: &str) {
    cx.sfx(Sfx::Pick);
    cx.fx(Fx::Pop { at: at.into() });
}

pub fn finish<M: 'static>(cx: &mut Cx<M>, share: f32) {
    cx.sfx(if share >= 0.6 { Sfx::Finish } else { Sfx::Level });
}

pub fn grade(share: f32) -> (&'static str, &'static str) {
    match share {
        s if s >= 0.95 => ("甲上", "excellent"),
        s if s >= 0.8 => ("甲", "very good"),
        s if s >= 0.6 => ("乙上", "good"),
        _ => ("加油", "keep going"),
    }
}
