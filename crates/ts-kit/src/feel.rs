use ts_core::prelude::*;

pub fn right<M: 'static>(cx: &mut Cx<M>, at: &str) {
    cx.sfx(Sfx::Right);
    cx.buzz(12);
    cx.fx(Fx::Pop { at: at.into() });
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
