use crate::sound::Speaker;
use ts_core::prelude::*;
use ts_packs::Passage;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tale {
    pub speaker: Speaker,
    from: usize,
    alone: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TaleMsg {
    Play,
    Slow,
    From(usize),
    Line(usize),
    Sound(Sound),
}

const SLOW: f32 = 0.75;

pub fn clips(p: &Passage, env: &Env) -> Option<Vec<Clip>> {
    p.lines.iter().map(|l| env.say(Voice::default(), l)).collect()
}

impl Tale {
    pub fn line(&self) -> Option<usize> {
        self.speaker.on.then_some(if self.alone { self.from } else { self.from + self.speaker.clip })
    }

    fn start<M: 'static>(&mut self, p: &Passage, cx: &mut Cx<M>, from: usize, rate: f32, wrap: impl Fn(TaleMsg) -> M + 'static) {
        let Some(clips) = clips(p, &cx.env) else { return };
        (self.from, self.alone) = (from, false);
        self.speaker.play(cx, Play::many(clips.into_iter().skip(from).collect()).rate(rate), move |s| wrap(TaleMsg::Sound(s)));
    }

    pub fn update<M: 'static>(&mut self, p: &Passage, m: TaleMsg, cx: &mut Cx<M>, wrap: impl Fn(TaleMsg) -> M + 'static) {
        match m {
            TaleMsg::Play if self.speaker.on => self.speaker.stop(cx),
            TaleMsg::Play => self.start(p, cx, 0, 1.0, wrap),
            TaleMsg::Slow => self.start(p, cx, 0, SLOW, wrap),
            TaleMsg::From(line) => self.start(p, cx, line, 1.0, wrap),
            TaleMsg::Line(line) if self.line() == Some(line) && self.alone => self.speaker.stop(cx),
            TaleMsg::Line(line) => {
                let Some(clip) = p.lines.get(line).and_then(|l| cx.env.say(Voice::default(), l)) else { return };
                (self.from, self.alone) = (line, true);
                self.speaker.play(cx, Play::one(clip), move |s| wrap(TaleMsg::Sound(s)));
            }
            TaleMsg::Sound(s) => {
                self.speaker.hear(&s);
            }
        }
    }

    pub fn player<M: Clone + 'static>(&self, p: &Passage, wrap: impl Fn(TaleMsg) -> M + 'static) -> Node<M> {
        let n = p.lines.len();
        let now = self.line();
        let parts = (0..n).map(|i| {
            button()
                .class("part")
                .class_if(now.is_some_and(|l| i < l), "past")
                .class_if(now == Some(i), "now")
                .aria(format!("Play from line {}", i + 1))
                .id(format!("part-{i}"))
                .on_click(wrap(TaleMsg::From(i)))
        });
        let name = if self.speaker.on { "Stop" } else { "Play the story" };
        div().class("tale").role("group").aria("The story").kid(self.speaker.button(name, Some(wrap(TaleMsg::Play)))).kid(
            div()
                .class("about")
                .kid(div().class("parts").kids(parts))
                .kid(
                    div()
                        .class("under")
                        .kid(
                            ts_core::prelude::p(now.map_or_else(|| format!("{n} lines"), |l| format!("Line {} of {n}", l + 1)))
                                .class("muted"),
                        )
                        .kid(btn("Play slowly").class("quiet").id("slow").on_click(wrap(TaleMsg::Slow))),
                )
                .kid(self.speaker.problem()),
        )
    }

    pub fn hear<M: Clone + 'static>(&self, line: usize, wrap: impl Fn(TaleMsg) -> M) -> Node<M> {
        let on = self.line() == Some(line);
        let one = Speaker { on, ..Speaker::default() };
        one.small(&format!("Play line {}", line + 1), Some(wrap(TaleMsg::Line(line)))).id(format!("hear-{line}"))
    }
}
