//! The screens of a round.

use crate::{App, Close, Item, Msg, Phase, Said, Who, lanes};
use ts_kit::prelude::*;
use ts_kit::sound::Rec;

impl App {
    pub(crate) fn end(&self, vx: &Vx) -> Node<Msg> {
        let missed = self.run.missed();
        let rows = self.run.ids.iter().zip(&self.items).filter(|(id, _)| missed.contains(&id.as_str())).filter_map(|(_, i)| match i {
            Item::Word(id) => vx.env.words.iter().find(|w| w.id == *id).map(|w| screen::word_row(vx, &w.w, &w.en)),
            Item::Phrase(id) => self
                .phrases
                .iter()
                .find(|s| s.id == *id)
                .map(|s| div().class("grow").kid(zh::line(&s.t).view(vx).class("small")).kid(p(s.en.clone()).class("muted"))),
        });
        let (close, n) = (self.run.count(Mark::Right), self.run.marks.len());
        end(&self.run, Msg::Start)
            .score(format!("You found {close} of {n} close to the model"))
            .review("Repeat these again", rows.collect())
            .view()
    }

    /// Time since the running sound or turn began, when it should be shown as movement.
    fn at(&self, on: bool) -> Option<f64> {
        (on && !self.still).then(|| (self.now - self.since).max(0.0))
    }

    pub(crate) fn echo(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let Some(said) = self.said(vx.env) else { return empty() };
        let recording = self.phase == Phase::Recording;
        let turn = recording || self.phase == Phase::Speaking;
        let head = match self.phase {
            _ if told => "Listen again if you like",
            Phase::Ready => "Listen, then repeat it at once",
            Phase::Opening | Phase::Playing => "Listen",
            Phase::Recording | Phase::Speaking => "Your turn: repeat it now",
            Phase::Playback => "How close was your voice?",
            Phase::Blocked => "Repeat it without a recording",
        };
        let text = match said.toks.as_slice() {
            [one] => {
                let syl = vx.env.word(&one.w).map(|w| w.syl.clone()).unwrap_or_default();
                zh::cells(&one.w, &syl, vx.ruby).class(match syl.len() {
                    0..=2 => "large",
                    3 => "",
                    _ => "small",
                })
            }
            all => zh::line(all).view(vx),
        };
        let body = div()
            .class("scene echo")
            .kid(h2(head).class("ask").class_if(turn, "turn").id("ask"))
            .kid(div().class("text").kid(text).kid(span().class("en").text(said.en.clone())))
            .kid(self.lanes(&said, told))
            .kid(self.model.voice())
            .kid(when(!told, || self.tools()));
        screen::scene(self.run.strip(), body, self.bar(told))
    }

    fn lanes(&self, said: &Said, told: bool) -> Node<Msg> {
        let free = told || matches!(self.phase, Phase::Ready | Phase::Playback | Phase::Blocked);
        let mine_ms = self.bars.last().map_or(0.0, |b| b.0);
        let speaking = self.phase == Phase::Speaking;
        // One scale for both, so a longer strip is a longer sound.
        let scale =
            [self.model_ms * 1.25, mine_ms * 1.06, if self.record { 0.0 } else { self.turn_ms() * 1.02 }].into_iter().fold(600.0, f64::max);
        let model = div()
            .class("lane")
            .kid(self.model.small("Play the model", Msg::Play(Who::Model)).id("model").hotkey(" ").disabled(!free))
            .kid(span().class("who").kid(span().text("Model")))
            .kid(lanes::model(&said.tones(), self.model_ms, scale, self.at(self.model.on)));
        let stop = self.phase == Phase::Recording;
        // Without a recording there is nothing to play, so the place of the button stays empty.
        let bare = !self.record && self.own.is_none();
        let button = if bare {
            span().class("speaker-place")
        } else if stop {
            button().class("speaker small rec on").id("stop").aria("Stop recording").hotkey("Enter").kid(icon("stop")).on_click(Msg::Stop)
        } else {
            self.mine.small("Play your voice", Msg::Play(Who::Mine)).id("mine").hotkey("m").disabled(!free || self.own.is_none())
        };
        let done = self.own.is_some() && free;
        let mine = div()
            .class("lane mine")
            .kid(button)
            .kid(
                span()
                    .class("who")
                    .kid(span().text(if bare { "Your turn" } else { "Your voice" }))
                    .kid(when(done, || span().class("num").text(format!("{:.1} s", mine_ms / 1000.0)))),
            )
            .kid(if !bare {
                lanes::mine(&self.bars, scale, self.at(self.mine.on))
            } else {
                lanes::turn(self.turn_ms(), scale, self.at(speaking))
            });
        div().class("lanes").id("lanes").kid(model).kid(mine)
    }

    /// The speed, and another try. They keep their place, so nothing moves when the turn changes.
    fn tools(&self) -> Node<Msg> {
        let free = matches!(self.phase, Phase::Ready | Phase::Playback);
        div()
            .class("row mid")
            .kid(btn("Slow").class("quiet").id("slow").hotkey("s").pressed(self.slow).disabled(!free).on_click(Msg::Slow))
            .kid(
                btn("Listen and repeat again")
                    .class("quiet")
                    .id("again")
                    .hotkey("r")
                    .disabled(self.phase != Phase::Playback)
                    .on_click(Msg::Go),
            )
    }

    fn bar(&self, told: bool) -> Node<Msg> {
        if told {
            let (kind, head) = match self.run.told() {
                Some(Mark::Right) => (Told::Ok, "Close to the model"),
                Some(Mark::Half) => (Told::Info, "Nearly close"),
                _ => (Told::Bad, "Not close yet"),
            };
            let what = match kind {
                Told::Ok => "It comes back later than the others.",
                _ => "It comes back in one of the next rounds.",
            };
            let next = if self.run.is_last() { "See the result" } else { "Next" };
            return verdict(kind, head).text(what).next(next, Msg::Next).view();
        }
        match self.phase {
            Phase::Ready => {
                let note = if self.model.failed { "The sound could not be played." } else { "Repeat the model as soon as it ends." };
                let go = btn("Listen and repeat").class("go").id("go").hotkey("Enter").focus_here().on_click(Msg::Go);
                dock(note, vec![go])
            }
            Phase::Opening => dock("Allow the microphone when your browser asks.", vec![]),
            Phase::Playing => dock("Repeat it as soon as it ends.", vec![]),
            Phase::Recording => dock("Speak now. The recording stops when you stop speaking.", vec![]),
            Phase::Speaking => {
                dock("Say it aloud now.", vec![btn("I have said it").class("go").id("said").hotkey("Enter").on_click(Msg::Stop)])
            }
            Phase::Playback => {
                let note = match (&self.own, self.record) {
                    (Some(_), _) => "Listen to both, then choose.",
                    (None, true) => "Nothing can be heard in the recording. Speak louder or closer to the microphone, and repeat it again.",
                    (None, false) => "Play the model again and think of how you said it.",
                };
                let rate = |label: &'static str, id: &'static str, key: &'static str, c: Close| {
                    btn(label).class("btn").id(id).hotkey(key).on_click(Msg::Rate(c))
                };
                dock(
                    note,
                    vec![
                        div()
                            .class("three")
                            .role("group")
                            .aria("How close was your voice?")
                            .kid(rate("Not close", "rate-not", "1", Close::Not))
                            .kid(rate("Nearly", "rate-nearly", "2", Close::Nearly))
                            .kid(rate("Close", "rate-close", "3", Close::Close)),
                    ],
                )
            }
            Phase::Blocked => verdict(Told::Bad, "The microphone cannot be used")
                .text(match &self.recorder.rec {
                    Rec::Unsupported(why) => why.clone(),
                    _ => "It is blocked. Allow it for this page in your browser's settings.".to_string(),
                })
                .text("You can also go on without it: say each item aloud and judge it yourself.")
                .button(btn("Try again").class("btn").id("retry").hotkey("t").on_click(Msg::Go))
                .next("Go on without recording", Msg::WithoutMic)
                .view(),
        }
    }
}
