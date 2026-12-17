//! Pitch-contour mirror: the learner says a word, and the line of the voice is drawn over the
//! line of the model.

pub mod chart;
pub mod voice;

use chart::{Chart, Moving};
use ts_kit::audio::contour;
use ts_kit::audio::pitch::{self, Contour};
use ts_kit::prelude::*;
use voice::Pause;

const ROUND: usize = 6;
/// The longest recording. A word takes about one second.
const LONGEST_MS: f64 = 5000.0;
/// The frame around the exercise. With the focus there, Enter, Space and the letters reach the
/// control they belong to, and do not press the button that was used last.
const STAGE: &str = "ts-stage";
/// How long the new line takes to appear.
const DRAW_MS: f64 = 380.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Length {
    One,
    More,
    #[default]
    Both,
}

impl Length {
    fn fits(self, w: &Word) -> bool {
        match self {
            Length::One => w.syl.len() == 1,
            Length::More => (2..=4).contains(&w.syl.len()),
            Length::Both => w.syl.len() <= 4,
        }
    }
}

/// What happens with the word on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Ready,
    /// The browser asks the learner for the microphone.
    Asking,
    Recording,
    Analysing,
    /// Both lines are on the chart.
    Overlay,
    /// No line could be drawn. `noise`: there was sound, but no voice in it.
    Quiet {
        noise: bool,
    },
    /// The microphone cannot be used.
    Blocked,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Ready => "ready",
            Phase::Asking => "asking-permission",
            Phase::Recording => "recording",
            Phase::Analysing => "analysing",
            Phase::Overlay => "overlay",
            Phase::Quiet { .. } => "too-quiet",
            Phase::Blocked => "error",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    length: Length,
    run: Run,
    curve: Option<Contour>,
    tries: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Model,
    Mine,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sweep {
    Draw,
    Play(Who),
}

pub struct App {
    pub length: Length,
    pub run: Run,
    pub phase: Phase,
    pub curve: Option<Contour>,
    /// Recordings of the word on the screen.
    pub tries: u32,
    pub recorder: Recorder,
    pub model: Speaker,
    pub mine: Speaker,
    /// The last recording. It is kept in memory only, so it is gone after a reload.
    own: Option<Recording>,
    pause: Pause,
    /// Counts recordings, so that a late answer from an earlier one is ignored.
    take: u32,
    /// What moves on the chart, when it began and how long it takes.
    sweep: Option<(Sweep, f64, f64)>,
    at: f32,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Length(Length),
    Start,
    Play(Who),
    Sound(Who, Sound),
    Record,
    Stop,
    Mic(u32, Mic),
    Measure,
    /// The learner compared the two lines: alike or not yet.
    Rate(bool),
    Skip,
}

impl App {
    fn word<'a>(&self, env: &'a Env) -> Option<&'a Word> {
        env.words.iter().find(|w| w.id == self.run.id())
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.phase = Phase::Ready;
        self.curve = None;
        self.own = None;
        self.tries = 0;
        self.sweep = None;
        self.model.reset();
        self.mine.reset();
        cx.focus(STAGE);
        self.play(Who::Model, cx);
    }
    fn play(&mut self, who: Who, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        self.sweep = None;
        self.model.on = false;
        self.mine.on = false;
        match who {
            Who::Model => {
                let Some(clip) = self.word(&env).and_then(|w| env.clip_word(w)) else { return };
                self.model.play(cx, Play::one(clip), |s| Msg::Sound(Who::Model, s));
            }
            Who::Mine => {
                let Some(r) = self.own.clone() else { return };
                self.mine.on = true;
                cx.play_back(r, |s| Some(Msg::Sound(Who::Mine, s)));
            }
        }
    }
    fn move_for(&mut self, what: Sweep, ms: f64, cx: &Cx<Msg>) {
        self.at = 0.0;
        self.sweep = (!cx.still).then_some((what, cx.now, ms));
    }
    fn record(&mut self, cx: &mut Cx<Msg>) {
        self.model.on = false;
        self.mine.on = false;
        self.sweep = None;
        self.take += 1;
        self.pause = Pause::default();
        self.phase = Phase::Asking;
        let take = self.take;
        self.recorder.start(cx, LONGEST_MS, move |m| Msg::Mic(take, m));
    }
    fn mic(&mut self, m: Mic, cx: &mut Cx<Msg>) {
        match &m {
            Mic::Recording => {
                self.phase = Phase::Recording;
                cx.buzz(15);
            }
            Mic::Level(l) if self.pause.hear(*l, cx.now) => cx.stop_recording(),
            Mic::Denied => {
                self.phase = Phase::Blocked;
                cx.report(ErrorCode::PermissionDenied, "The microphone is blocked.");
            }
            Mic::Unsupported(why) => {
                self.phase = Phase::Blocked;
                cx.report(ErrorCode::Unsupported, why.clone());
            }
            _ => {}
        }
        if let Some(r) = self.recorder.hear(m, cx.now) {
            self.tries += 1;
            self.curve = None;
            self.own = Some(voice::trim(&r));
            self.phase = Phase::Analysing;
            // The screen says what happens before the measuring keeps the page busy.
            cx.after(30.0, Msg::Measure);
        }
    }
    fn measure(&mut self, cx: &mut Cx<Msg>) {
        let Some(r) = self.own.as_ref().filter(|_| self.phase == Phase::Analysing) else { return };
        match pitch::hear(&r.samples, r.rate) {
            pitch::Heard::Voice(c) => {
                self.curve = Some(c);
                self.phase = Phase::Overlay;
                self.move_for(Sweep::Draw, DRAW_MS, cx);
                cx.sfx(Sfx::Whoosh);
                cx.focus(STAGE);
            }
            quiet => {
                self.own = None;
                self.phase = Phase::Quiet { noise: quiet == pitch::Heard::NoVoice };
                cx.sfx(Sfx::Drop);
                cx.focus(STAGE);
            }
        }
    }
    fn go_on(&mut self, cx: &mut Cx<Msg>) {
        self.take += 1;
        cx.stop_recording();
        cx.hush();
        if self.run.next(cx, json!({ "length": self.length })) {
            self.phase = Phase::Ready;
            self.curve = None;
            self.own = None;
            self.tries = 0;
            self.sweep = None;
        } else {
            self.ask(cx);
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 14,
        slug: "pitch-contour-mirror",
        title: "Pitch-contour mirror",
        how: "The wide line shows the tones of the word. Press the red button and say the word. The line of your voice appears over the wide line. Compare the two lines, and record the word again as often as you like. A word that was recorded by a person can also be played.",
        packs: &[],
        states: &["idle", "ready", "asking-permission", "recording", "analysing", "overlay", "too-quiet", "done", "error"],
        note: "The line shows the pitch of your voice and nothing else. It cannot tell you whether a tone was right. Listen to both as well.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if !cx.env.words.iter().any(|w| Length::Both.fits(w)) {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut app = App {
            length: cx.env.option("length", Length::default()),
            run: Run::default(),
            phase: Phase::Ready,
            curve: None,
            tries: 0,
            recorder: Recorder::default(),
            model: Speaker::default(),
            mine: Speaker::default(),
            own: None,
            pause: Pause::default(),
            take: 0,
            sweep: None,
            at: 0.0,
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.run.ids.iter().all(|id| cx.env.words.iter().any(|w| w.id == *id))
        {
            (app.length, app.run, app.curve, app.tries) = (s.length, s.run, s.curve, s.tries);
            app.run.resume(cx.now);
            if app.curve.is_some() {
                app.phase = Phase::Overlay;
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Length(l) => self.length = l,
            Msg::Start => {
                let n = cx.env.option("rounds", ROUND);
                let mut words = pick::words(cx, n, |w| self.length.fits(w));
                if words.is_empty() {
                    words = pick::words(cx, n, |w| Length::Both.fits(w));
                }
                words.sort_by_key(|w| w.syl.len());
                self.run = Run::start(words.into_iter().map(|w| w.id).collect(), cx.now);
                self.ask(cx);
            }
            Msg::Play(who) => self.play(who, cx),
            Msg::Sound(who, s) => {
                if matches!(s, Sound::Started) {
                    let ms = match who {
                        Who::Model => 300.0 * self.word(&cx.env).map_or(1, |w| w.syl.len()) as f64,
                        Who::Mine => self.own.as_ref().map_or(0.0, |r| f64::from(r.seconds()) * 1000.0),
                    };
                    self.move_for(Sweep::Play(who), ms, cx);
                }
                let speaker = if who == Who::Model { &mut self.model } else { &mut self.mine };
                if speaker.hear(&s) {
                    self.sweep = None;
                }
            }
            Msg::Record => self.record(cx),
            Msg::Stop => self.recorder.stop(cx),
            Msg::Mic(take, m) if take == self.take => self.mic(m, cx),
            Msg::Mic(..) => {}
            Msg::Measure => self.measure(cx),
            Msg::Rate(alike) => {
                if self.phase != Phase::Overlay || self.run.stage != Stage::Ask {
                    return;
                }
                let Some(w) = self.word(&cx.env).map(|w| w.w.clone()) else { return };
                let ms = self.run.judge(cx, if alike { Mark::Right } else { Mark::Half }, "chart");
                let r = Scored::new(self.run.id()).right(alike).ms(ms).word(&w).skill(Skill::Speak);
                cx.result(r.with("mode", "self").with("tries", self.tries).with("replays", self.model.replays()));
                self.go_on(cx);
            }
            Msg::Skip => {
                if self.run.stage == Stage::Ask {
                    self.run.judge(cx, Mark::Skip, "chart");
                    self.go_on(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start(
                "Say a word and see the line of your voice over the line of the model. The higher the line, the higher the voice.",
                Msg::Start,
            )
            .mark(vx, "鏡", "ㄐㄧㄥˋ", "mirror")
            .kid(choice(
                "Words with",
                [("One syllable", Length::One), ("Two or more", Length::More), ("Both", Length::Both)]
                    .map(|(s, l)| (s.into(), self.length == l, Msg::Length(l)))
                    .to_vec(),
            ))
            .kid(p("You need a microphone. Your recordings stay on this device and are not kept.").class("note"))
            .view(),
            Stage::Done => self.end(vx),
            _ => self.mirror(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Done => "done",
            _ => self.phase.name(),
        }
    }

    fn save(&self) -> Value {
        json!(Saved { length: self.length, run: self.run.clone(), curve: self.curve.clone(), tries: self.tries })
    }

    fn animating(&self) -> bool {
        self.sweep.is_some()
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        let Some((what, from, ms)) = self.sweep else { return };
        self.at = ((cx.now - from) / ms.max(1.0)).clamp(0.0, 1.0) as f32;
        if self.at >= 1.0 && what == Sweep::Draw {
            self.sweep = None;
        }
    }
}

impl App {
    fn end(&self, vx: &Vx) -> Node<Msg> {
        let (alike, seen) = (self.run.count(Mark::Right), self.run.marks.iter().filter(|m| **m != Mark::Skip).count());
        let rows = self.run.missed().into_iter().filter_map(|id| vx.env.words.iter().find(|w| w.id == id));
        let score = match seen {
            0 => "No word was recorded in this round".to_string(),
            1 => format!("You found {alike} of 1 line like the model"),
            n => format!("You found {alike} of {n} lines like the model"),
        };
        end(&self.run, Msg::Start)
            .score(score)
            .share(if seen == 0 { 0.0 } else { alike as f32 / seen as f32 })
            .review(
                if seen == 0 { "The words of this round" } else { "Say these again" },
                rows.map(|w| screen::word_row(vx, &w.w, &w.en)).collect(),
            )
            .view()
    }

    fn mirror(&self, vx: &Vx) -> Node<Msg> {
        let Some(w) = self.word(vx.env) else { return empty() };
        let spoken = ts_kit::lang::sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
        let tones: Vec<u8> = spoken.iter().map(|s| s.spoken).collect();
        let moving = match self.sweep {
            Some((Sweep::Draw, ..)) => Moving::Drawn(self.at),
            Some((Sweep::Play(Who::Model), ..)) => Moving::Model(self.at),
            Some((Sweep::Play(Who::Mine), ..)) => Moving::Mine(self.at),
            None => Moving::Nothing,
        };
        let busy = matches!(self.phase, Phase::Asking | Phase::Recording | Phase::Analysing);
        let key = |class: &'static str, label: &'static str, on: bool| {
            button().class("btn line-key").class_if(on, "on").kid(el("i").class(class)).kid(span().text(label))
        };
        let recorded = vx.env.clip_word(w).is_some();
        let body = div()
            .class("scene mirror")
            .kid(
                div()
                    .class("prompt")
                    .kid(zh::cells(&w.w, &w.syl, vx.ruby).class_if(w.syl.len() > 2, "small"))
                    .kid(span().class("en").text(w.en.clone())),
            )
            .kid(Chart { word: &w.w, tones: &tones, heard: self.curve.as_ref(), moving }.view())
            .kid(when(spoken.iter().any(|s| s.spoken != s.citation), || p(chart::change(&spoken).unwrap_or_default()).class("note")))
            .kid(
                div()
                    .class("trio")
                    .kid(when(recorded, || {
                        key("model", "Model", self.model.on)
                            .id("model")
                            .aria("Play the model")
                            .hotkey(" ")
                            .disabled(busy)
                            .on_click(Msg::Play(Who::Model))
                    }))
                    .kid(self.record_button())
                    .kid(
                        key("mine", "Your voice", self.mine.on)
                            .id("mine")
                            .aria("Play your voice")
                            .hotkey("m")
                            .disabled(busy || self.own.is_none())
                            .on_click(Msg::Play(Who::Mine)),
                    )
                    .kid(self.model.problem()),
            );
        screen::scene(self.run.strip(), body, self.bar(&tones, recorded))
    }

    /// The record button. Enter presses it, except while Enter answers the question below.
    fn record_button(&self) -> Node<Msg> {
        let mut n = self.recorder.view(Msg::Record, Msg::Stop);
        if let (Node::El(e), true) = (&mut n, self.phase != Phase::Overlay) {
            e.kids[0] = std::mem::replace(&mut e.kids[0], empty()).hotkey("Enter");
        }
        n
    }

    fn bar(&self, tones: &[u8], recorded: bool) -> Node<Msg> {
        let skip = |s: &'static str| btn(s).class("quiet").id("skip").hotkey("n").on_click(Msg::Skip);
        match (self.phase, &self.curve) {
            (Phase::Overlay, Some(c)) => verdict(Told::Info, chart::hint(c, &contour::word(tones)))
                .text("Is your line like the wide line? Press the red button to record again.")
                .button(
                    div()
                        .class("two")
                        .kid(btn("Not yet").class("btn").id("no").hotkey("x").on_click(Msg::Rate(false)))
                        .kid(btn("Yes").class("go").id("yes").hotkey("Enter").focus_here().on_click(Msg::Rate(true))),
                )
                .view(),
            (Phase::Asking, _) => dock("Allow the microphone when your browser asks.", vec![]),
            (Phase::Recording, _) => dock("Say the word now. The recording stops when you stop speaking.", vec![]),
            (Phase::Analysing, _) => dock("Drawing the line of your voice.", vec![]),
            (Phase::Quiet { noise }, _) => {
                let head = if noise { "No voice was found" } else { "Too quiet" };
                let what = if noise {
                    "The recording has only noise in it. Go to a quieter place or closer to the microphone, then record again."
                } else {
                    "The recording is nearly silent. Speak louder or closer to the microphone, then record again."
                };
                verdict(Told::Bad, head).text(what).button(skip("Skip this word")).view()
            }
            (Phase::Blocked, _) => verdict(Told::Bad, "The microphone cannot be used")
                .text("You can still look at the line of each word.")
                .button(skip("Next word"))
                .view(),
            _ => {
                let what = match (self.run.marks.is_empty(), recorded) {
                    (true, _) => "The wide line shows the tones. Press the red button and say the word.",
                    (false, true) => "Play the model, or press the red button and say the word.",
                    (false, false) => "Press the red button and say the word.",
                };
                dock(what, vec![skip("Skip this word")])
            }
        }
    }
}

ts_kit::applet!(App);
