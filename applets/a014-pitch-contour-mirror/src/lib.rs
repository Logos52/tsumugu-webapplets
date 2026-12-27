pub mod chart;

use ts_kit::audio::pitch::{self, Contour, Heard as Line};
use ts_kit::lang::sandhi;
use ts_kit::packs::BookPack;
use ts_kit::prelude::*;
use ts_kit::voice::{Pause, from_to, trim};

pub const ROUND: usize = 6;
const LONGEST_WORD: usize = 4;
const CLEAR: &str = include_str!("clear.txt");
const LONGEST: f64 = 5000.0;
const SILENCE: f64 = 700.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Ready,
    Asking,
    Recording,
    Both,
    Quiet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Word,
    You,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    pub sound: Recording,
    pub line: Contour,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    from: u8,
    round_from: u8,
    #[serde(default)]
    page: String,
    run: Run,
    words: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Playing {
    at: usize,
    who: Who,
    then_you: bool,
    since: Option<f64>,
}

pub struct App {
    book: BookPack,
    pub source: book::Source,
    round_from: u8,
    pub run: Run,
    pub words: Vec<Word>,
    pub next: Vec<Word>,
    lines: BTreeMap<String, Option<Contour>>,
    pub phase: Phase,
    pub takes: Vec<Option<Take>>,
    recorder: Recorder,
    pause: Pause,
    turn: u32,
    speaker: Speaker,
    playing: Option<Playing>,
    dot: f32,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Start,
    Line(String, f32, Option<Recording>),
    Hear(usize, Who, bool),
    Sound(Sound),
    Record,
    Stop,
    Mic(u32, Mic),
    Next,
}

fn middle_of(voice: &str, w: &str) -> Option<f32> {
    let mut line = CLEAR.lines().map(|l| l.split(' ')).find_map(|mut l| (l.next() == Some(voice)).then_some(l))?;
    let middle = line.next()?.parse().ok()?;
    line.any(|x| x == w).then_some(middle)
}

fn recording(env: &Env, w: &Word) -> Option<(Clip, f32)> {
    (0..w.audio.len()).filter_map(|n| env.say(Voice::for_tones(n), w)).find_map(|c| {
        let voice = w.audio.iter().find(|a| a.url == c.url)?;
        Some((c, middle_of(&voice.speaker, &w.w)?))
    })
}

pub fn clip(env: &Env, w: &Word) -> Option<Clip> {
    recording(env, w).map(|(c, _)| c)
}

fn spoken(w: &Word) -> Vec<u8> {
    sandhi::apply(&[(w.w.clone(), w.syl.clone())]).iter().map(|s| s.spoken).collect()
}

fn louder(r: Recording) -> Recording {
    let peak = r.samples.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    let by = (0.8 / peak.max(1e-3)).clamp(1.0, 12.0);
    Recording { rate: r.rate, samples: Rc::new(r.samples.iter().map(|v| v * by).collect()) }
}

impl App {
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let pool = self.source.words(&env, &self.book, self.source.lesson);
        let fits = |w: &Word| (1..=LONGEST_WORD).contains(&w.syl.len()) && clip(&env, w).is_some();
        let mut words = pick::ranked(&mut cx.rng, &cx.store, env.meta.slug, &pool, fits);
        words.sort_by_key(|w| self.words.iter().any(|old| old.id == w.id));
        words.truncate(ROUND);
        self.next = words;
        self.load(cx, false);
    }

    fn load(&mut self, cx: &mut Cx<Msg>, this_round: bool) {
        let env = cx.env.clone();
        let words = if this_round { &self.words } else { &self.next };
        let clips: Vec<(Clip, f32)> = words.iter().filter_map(|w| recording(&env, w)).collect();
        for (c, middle) in clips.iter().filter(|(c, _)| !self.lines.contains_key(&c.url)) {
            let (url, middle) = (c.url.clone(), *middle);
            cx.sound_of(c.clone(), move |r| Some(Msg::Line(url.clone(), middle, r)));
        }
        cx.preload(clips.into_iter().map(|(c, _)| c));
    }

    pub fn line(&self, env: &Env, w: &Word) -> Contour {
        let measured = clip(env, w).and_then(|c| self.lines.get(&c.url).cloned().flatten());
        measured.unwrap_or_else(|| chart::from_tones(&spoken(w)))
    }

    fn quiet(&mut self) {
        self.playing = None;
        self.speaker.on = false;
    }

    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.phase = Phase::Ready;
        self.speaker.reset();
        self.hear(self.run.at(), Who::Word, false, cx);
    }

    fn hear(&mut self, at: usize, who: Who, then_you: bool, cx: &mut Cx<Msg>) {
        self.quiet();
        match who {
            Who::Word => {
                let Some(c) = self.words.get(at).and_then(|w| clip(&cx.env, w)) else { return };
                self.speaker.play(cx, Play::one(c), Msg::Sound);
            }
            Who::You => {
                let Some(t) = self.takes.get(at).cloned().flatten() else { return };
                self.speaker.on = true;
                cx.play_back(t.sound, |s| Some(Msg::Sound(s)));
            }
        }
        self.playing = Some(Playing { at, who, then_you, since: None });
    }

    fn sound(&mut self, s: Sound, cx: &mut Cx<Msg>) {
        let over = self.speaker.hear(&s);
        let Some(p) = &mut self.playing else { return };
        if matches!(s, Sound::Started) {
            p.since = Some(cx.now);
            self.dot = 0.0;
        }
        if over {
            let (at, go_on) = (p.at, p.then_you && !self.speaker.failed);
            self.playing = None;
            if go_on {
                self.hear(at, Who::You, false, cx);
            }
        }
    }

    fn record(&mut self, cx: &mut Cx<Msg>) {
        self.quiet();
        self.turn += 1;
        self.pause = Pause::default();
        self.phase = Phase::Asking;
        let turn = self.turn;
        self.recorder.start(cx, LONGEST, move |m| Msg::Mic(turn, m));
    }

    fn mic(&mut self, m: Mic, cx: &mut Cx<Msg>) {
        match &m {
            Mic::Recording => self.phase = Phase::Recording,
            Mic::Level(l) if self.pause.hear(*l, cx.now, SILENCE) => cx.stop_recording(),
            Mic::Denied | Mic::Unsupported(_) => {
                self.phase = Phase::Ready;
                cx.focus("next");
            }
            _ => {}
        }
        if let Some(r) = self.recorder.hear(m, cx.now) {
            self.recorder.last = None;
            self.compare(&r, cx);
        }
    }

    fn compare(&mut self, r: &Recording, cx: &mut Cx<Msg>) {
        let at = self.run.at();
        let sound = trim(r);
        let Line::Voice(line) = pitch::hear(&sound.samples, sound.rate) else {
            self.phase = Phase::Quiet;
            return;
        };
        let whole = match from_to(&sound) {
            Some((_, end)) => chart::to_the_end(chart::smooth(line), end),
            None => chart::smooth(line),
        };
        let line = chart::beside(whole, &self.line(&cx.env, &self.words[at]));
        self.takes[at] = Some(Take { sound: louder(sound), line });
        self.phase = Phase::Both;
        cx.focus("next");
        self.hear(at, Who::Word, true, cx);
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 14,
        slug: "pitch-contour-mirror",
        title: "Say it and compare",
        how: "Listen to a word and say it yourself. Then you hear both, one after the other, and see the line of each voice: up is high, down is low. You can go on without recording anything.",
        packs: &["book1"],
        states: &["idle", "ready", "asking", "recording", "comparing", "quiet", "done", "error"],
        keys: &[],
        note: "The line shows how high your voice is and nothing else. It cannot tell you whether a tone was right, so listen as well.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let env = cx.env.clone();
        let book: BookPack = env.pack("book1")?;
        let source = book::Source::new(&env, &book);
        let mut app = App {
            book,
            round_from: source.lesson,
            source,
            run: Run::default(),
            words: vec![],
            next: vec![],
            lines: BTreeMap::new(),
            phase: Phase::Ready,
            takes: vec![],
            recorder: Recorder::default(),
            pause: Pause::default(),
            turn: 0,
            speaker: Speaker::default(),
            playing: None,
            dot: 0.0,
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            let here = s.page == app.source.page;
            app.source.choose(s.from);
            let pool = app.source.words(&env, &app.book, s.round_from);
            let words: Vec<Word> = s.words.iter().filter_map(|id| pool.iter().find(|w| w.id == *id).cloned()).collect();
            if here && words.len() == s.words.len() && words.len() == s.run.ids.len() {
                app.takes = vec![None; words.len()];
                (app.round_from, app.run, app.words) = (s.round_from, s.run, words);
                app.run.resume(cx.now);
            }
        }
        match app.run.stage {
            Stage::Idle | Stage::Done => app.prepare(cx),
            Stage::Ask | Stage::Told => app.load(cx, true),
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::From(n) => {
                self.source.choose(n);
                self.prepare(cx);
            }
            Msg::Start => {
                if self.next.is_empty() {
                    self.prepare(cx);
                }
                if self.next.is_empty() {
                    return;
                }
                self.words = std::mem::take(&mut self.next);
                self.round_from = self.source.lesson;
                self.takes = vec![None; self.words.len()];
                self.run = Run::start(self.words.iter().map(|w| w.id.clone()).collect(), cx.now);
                self.ask(cx);
            }
            Msg::Line(url, middle, r) => {
                let line = r.and_then(|r| match pitch::hear(&r.samples, r.rate) {
                    Line::Voice(c) => Some(chart::at_its_height(chart::smooth(c), middle)),
                    _ => None,
                });
                self.lines.insert(url, line);
            }
            Msg::Hear(at, who, then_you) => self.hear(at, who, then_you, cx),
            Msg::Sound(s) => self.sound(s, cx),
            Msg::Record => self.record(cx),
            Msg::Stop => self.recorder.stop(cx),
            Msg::Mic(turn, m) if turn == self.turn => self.mic(m, cx),
            Msg::Mic(_, m) => {
                if m == Mic::Recording {
                    cx.stop_recording();
                }
            }
            Msg::Next => {
                self.turn += 1;
                if matches!(self.phase, Phase::Asking | Phase::Recording) {
                    self.recorder.stop(cx);
                    self.recorder.rec = Default::default();
                }
                self.quiet();
                cx.hush();
                self.run.record(Mark::Skip, cx.now);
                let said = self.takes.iter().flatten().count();
                if self.run.next(cx, json!({ "said": said, "lesson": self.round_from })) {
                    self.phase = Phase::Ready;
                    self.prepare(cx);
                } else {
                    self.ask(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => self.first(vx),
            Stage::Done => self.last(vx),
            _ => self.word(vx),
        }
    }

    fn state(&self) -> &'static str {
        match (self.run.stage, self.phase) {
            (Stage::Idle, _) => "idle",
            (Stage::Done, _) => "done",
            (_, Phase::Ready) => "ready",
            (_, Phase::Asking) => "asking",
            (_, Phase::Recording) => "recording",
            (_, Phase::Both) => "comparing",
            (_, Phase::Quiet) => "quiet",
        }
    }

    fn save(&self) -> Value {
        let words = self.words.iter().map(|w| w.id.clone()).collect();
        let (from, page) = (self.source.chosen, self.source.page.clone());
        json!(Saved { from, round_from: self.round_from, page, run: self.run.clone(), words })
    }

    fn animating(&self) -> bool {
        self.run.stage == Stage::Ask && self.playing.is_some_and(|p| p.since.is_some())
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        if let Some(since) = self.playing.and_then(|p| p.since) {
            self.dot = ((cx.now - since) / 1000.0) as f32;
        }
    }
}

impl App {
    fn first(&self, vx: &Vx) -> Node<Msg> {
        let there_are = !self.next.is_empty();
        start("Hear a word, say it, then listen to both and look at the two lines.", Msg::Start)
            .sign("mic")
            .kid(self.source.chooser(vx.env, &self.book, Msg::From))
            .kid(
                p("Your browser asks for the microphone when you press it. What you say stays on this device and is gone when you leave.")
                    .class("note"),
            )
            .needs_recordings(vx, there_are)
            .view()
    }

    fn last(&self, vx: &Vx) -> Node<Msg> {
        let rows = self.words.iter().enumerate().filter(|(i, _)| self.takes.get(*i).is_some_and(Option::is_some)).map(|(i, w)| {
            let on = self.playing.is_some_and(|p| p.at == i);
            let one = Speaker { on, ..Speaker::default() };
            span()
                .class("row grow")
                .kid(one.small(&format!("Play {}, then you", w.w), Some(Msg::Hear(i, Who::Word, true))))
                .kid(span().class("line small").kid(zh::said(w, vx.ruby)))
                .kid(span().class("grow").text(w.en.clone()))
        });
        end(&Run::default(), Msg::Start)
            .score("That was the last word")
            .review("Hear each word and yourself again", rows.collect())
            .kid(self.source.chooser(vx.env, &self.book, Msg::From))
            .label(if self.source.lesson == self.round_from { "Practice again" } else { "Start" })
            .view()
    }

    fn word(&self, vx: &Vx) -> Node<Msg> {
        let at = self.run.at();
        let w = &self.words[at];
        if clip(vx.env, w).is_none() && self.phase == Phase::Ready {
            return screen::out_of_reach(vx, self.run.strip(), Msg::Next);
        }
        let take = self.takes[at].as_ref();
        let playing = |who: Who| self.playing.is_some_and(|p| p.who == who);
        let dot = self.playing.filter(|p| p.since.is_some() && !vx.still).map(|p| (p.who == Who::You, self.dot));
        let word = div()
            .class("prompt")
            .kid(zh::cells(&w.w, &w.syl, vx.ruby.always()).class_if(w.syl.len() > 2, "small"))
            .kid(span().class("en").text(w.en.clone()));
        let busy = matches!(self.phase, Phase::Asking | Phase::Recording);
        let part = |b: Node<Msg>, class: &'static str, name: &'static str| {
            div().class("part").class(class).kid(b).kid(span().hidden_from_readers().text(name))
        };
        let hear = |who: Who, name: &'static str, key: &'static str, can: bool| {
            let one = Speaker { on: playing(who), ..Speaker::default() };
            one.small(name, Some(Msg::Hear(at, who, false))).id(if who == Who::You { "you" } else { "word" }).hotkey(key).disabled(!can)
        };
        let buttons = div()
            .class("say-it")
            .kid(part(hear(Who::Word, "Play the word", " ", !busy), "word", "The word"))
            .kid(self.microphone())
            .kid(part(hear(Who::You, "Play your voice", "y", !busy && take.is_some()), "you", "You"));
        let body = div()
            .class("scene")
            .kid(word)
            .kid(chart::view(&spoken(w), &self.line(vx.env, w), take.map(|t| &t.line), dot))
            .kid(buttons)
            .kid(self.speaker.problem());
        screen::scene(self.run.strip(), body, self.told(at))
    }

    fn microphone(&self) -> Node<Msg> {
        let on = self.phase == Phase::Recording;
        let name = match self.phase {
            Phase::Asking => "Waiting for the microphone",
            Phase::Recording => "Stop recording",
            Phase::Both | Phase::Quiet => "Say it again",
            Phase::Ready => "Say the word",
        };
        let mic = button()
            .class("speaker rec")
            .class_if(on, "on")
            .id("record")
            .hotkey("r")
            .aria(name)
            .disabled(self.phase == Phase::Asking)
            .kid(icon(if on { "stop" } else { "mic" }))
            .on_click(if on { Msg::Stop } else { Msg::Record });
        let level = if let ts_kit::sound::Rec::On { level, .. } = self.recorder.rec { level } else { 0.0 };
        let caption = match self.phase {
            Phase::Asking => "One moment",
            Phase::Recording => "Say it now",
            Phase::Both | Phase::Quiet => "Say it again",
            Phase::Ready => "Say it",
        };
        div().class("part").kid(mic).kid(span().class_if(on, "live").hidden_from_readers().text(caption)).kid(
            span().class("meter").class_if(!on, "off").hidden_from_readers().kid(el("i").style(format!("transform:scaleX({level:.2})"))),
        )
    }

    fn told(&self, at: usize) -> Node<Msg> {
        let next = if self.run.is_last() { "Finish" } else { "Next" };
        let go_on = || btn(next).class("btn").id("next").key("go").hotkey("n").on_click(Msg::Next);
        match self.phase {
            Phase::Both => verdict(Told::Info, "Where do the two lines differ?")
                .text("Say it again, or go on.")
                .button(btn("Hear both").class("btn").id("both").hotkey("b").on_click(Msg::Hear(at, Who::Word, true)))
                .next(next, Msg::Next)
                .view(),
            Phase::Quiet => verdict(Told::Info, "No voice was heard")
                .text("Come a little closer to the microphone and press it again.")
                .button(go_on())
                .view(),
            Phase::Asking => dock("Your browser may ask to use the microphone.", vec![go_on()]),
            Phase::Recording => dock("It stops by itself when you stop speaking.", vec![go_on()]),
            Phase::Ready if self.recorder.is_blocked() => verdict(Told::Info, "No microphone here")
                .text("Say the word out loud after the voice instead.")
                .next(next, Msg::Next)
                .view(),
            Phase::Ready => dock("Listen, then press the microphone and say the word. Or just go on.", vec![go_on()]),
        }
    }
}

ts_kit::applet!(App);
