//! Tone ID drill: hear a syllable and say which tone it has. The voice changes with every
//! syllable. The answer draws the tone on five lines, from low to high, as it sounds.

mod draw;
pub mod trials;

use draw::{Pen, RIGHT, YOURS};
use trials::{Trial, Voices, computer_voice, weakest};
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::packs::LexEntry;
use ts_kit::prelude::*;

/// What each tone does, for the result and for screen readers.
pub const DOES: [&str; 5] = [
    "stays high and level",
    "rises from the middle to the top",
    "is low, then rises a little",
    "falls from high to low",
    "is short and light",
];

pub fn name(tone: u8) -> String {
    if tone < 5 { format!("Tone {tone}") } else { "Neutral".into() }
}

/// The name inside a sentence.
fn named(tone: u8) -> String {
    if tone < 5 { format!("tone {tone}") } else { "the neutral tone".into() }
}

fn does(tone: u8) -> &'static str {
    DOES[usize::from(tone.clamp(1, 5)) - 1]
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    trials: Vec<Trial>,
    chosen: Option<u8>,
    replays: u32,
}

pub struct App {
    pub voices: Voices,
    pub run: Run,
    /// The trials of this round, one for each item of `run`.
    pub trials: Vec<Trial>,
    pub chosen: Option<u8>,
    pub speaker: Speaker,
    /// A common word of one character with the sound that was played.
    example: Option<LexEntry>,
    pen: Pen,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Play,
    Slow,
    Sound(Sound),
    /// Index of the button: tone 1 is 0, neutral is 4.
    Pick(usize),
    Both,
    /// Play one of the trials from the last screen.
    Replay(usize),
    Next,
}

impl App {
    pub fn trial(&self) -> &Trial {
        &self.trials[self.run.at()]
    }
    /// How to play a trial, with the tones it has or with others.
    fn sound(&self, t: &Trial, tones: &[u8]) -> Option<Play> {
        let voice = computer_voice(&t.speaker);
        let url = if t.url.is_none() || tones == t.tones {
            t.url.clone()
        } else {
            // The same speaker may have recorded the same syllable with the other tone.
            self.voices.pool.iter().find(|p| p.speaker == t.speaker && p.syl == t.syl && p.tones == tones)?.url.clone()
        };
        let clip = Clip { text: t.w.clone(), syl: t.syl.iter().cloned().zip(tones.iter().copied()).collect(), url };
        let recorded = clip.url.is_some();
        let play = Play::one(clip);
        Some(match voice {
            Some(n) if !recorded => play.voice(Voice::Computer(n)),
            _ => play,
        })
    }
    /// The sound of the right answer, then the sound of the answer that was chosen.
    fn both(&self) -> Option<Play> {
        let t = self.trial();
        let chosen = self.chosen.filter(|c| *c != t.tone())?;
        let (a, b) = (self.sound(t, &t.tones)?, self.sound(t, &t.tones_with(chosen))?);
        Some(Play { voice: a.voice, ..Play::many([a.clips, b.clips].concat()) })
    }
    fn say(&mut self, cx: &mut Cx<Msg>, i: usize, rate: f32) {
        let Some(play) = self.trials.get(i).and_then(|t| self.sound(t, &t.tones)) else { return };
        self.speaker.play(cx, play.rate(rate), Msg::Sound);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.chosen = None;
        self.pen = Pen::default();
        self.speaker = Speaker::default();
        self.say(cx, self.run.at(), 1.0);
    }
    fn find_example(&mut self, env: &Env) {
        self.example = None;
        if self.run.stage == Stage::Told && self.trial().w.is_empty() {
            let syl = self.trial().syls();
            let fits = |e: &&LexEntry| e.w.chars().count() == 1 && parse_zhuyin(&e.zy).is_some_and(|s| s == syl);
            // A word the learner has on the list is a better example than another one.
            let known = |e: &&LexEntry| fits(e) && env.word(&e.w).is_some();
            self.example = env.lex.iter().find(known).or_else(|| env.lex.iter().find(fits)).cloned();
        }
    }
    /// Right answers and all answers for each tone of this round.
    pub fn by_tone(&self) -> [(usize, usize); 5] {
        let mut out = [(0, 0); 5];
        for (t, m) in self.trials.iter().zip(&self.run.marks) {
            let of = &mut out[usize::from(t.tone()) - 1];
            of.0 += usize::from(*m == Mark::Right);
            of.1 += 1;
        }
        out
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 12,
        slug: "tone-id-drill",
        title: "Tone ID drill",
        how: "Listen and press the tone you hear. The pictures on the buttons show how the voice moves: up is high, down is low. In words of two syllables, listen to the second one.",
        packs: &["tones", "sounds"],
        states: &["idle", "playing", "choosing", "feedback", "done", "error"],
        note: "The computer voices are made on your device. They show the tones clearly, but they do not sound like a person.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let voices = Voices::new(&cx.env)?;
        let mut app = App {
            voices,
            run: Run::default(),
            trials: vec![],
            chosen: None,
            speaker: Speaker::default(),
            example: None,
            pen: Pen::default(),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.trials.len() == s.run.ids.len()
            && s.trials.iter().all(|t| app.voices.pool.contains(t))
        {
            (app.run, app.trials, app.chosen) = (s.run, s.trials, s.chosen);
            app.speaker.plays = s.replays;
            app.run.resume(cx.now);
            app.find_example(&cx.env);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let weak = weakest(&cx.store, cx.env.meta.slug, &mut cx.rng);
                let before = self.trials.last().map(|t| t.speaker.clone()).unwrap_or_default();
                self.trials = self.voices.round(&mut cx.rng, &weak, &before);
                self.run = Run::start(self.trials.iter().map(|t| t.id.clone()).collect(), cx.now);
                self.ask(cx);
            }
            Msg::Play => self.say(cx, self.run.at(), 1.0),
            Msg::Slow => self.say(cx, self.run.at(), 0.65),
            Msg::Replay(i) => self.say(cx, i, 1.0),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
                // After the answer, the curve is drawn while the voice speaks.
                if let (Sound::At(i), Stage::Told, false) = (&s, self.run.stage, cx.still) {
                    let ms = 420.0 * self.trial().syl.len() as f64;
                    self.pen.draw(if *i == 0 { RIGHT } else { YOURS }, cx.now, ms);
                }
            }
            Msg::Pick(i) => {
                if self.run.stage != Stage::Ask {
                    return;
                }
                let chosen = i as u8 + 1;
                let t = self.trial().clone();
                let right = chosen == t.tone();
                self.chosen = Some(chosen);
                let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("opt-{i}"));
                let mut r = Scored::new(&t.id).right(right).ms(ms).skill(Skill::Tone);
                if !t.w.is_empty() {
                    r = r.word(&t.w);
                }
                if !right {
                    r = r.error(ErrorType::Tone);
                }
                r = r.with("expected", t.tone()).with("chosen", chosen);
                cx.result(r.with("voice", t.speaker.as_str()).with("replays", self.speaker.replays()));
                cx.hush();
                self.speaker.on = false;
                self.find_example(&cx.env);
                if !cx.still {
                    self.pen.draw(RIGHT, cx.now, 380.0);
                }
            }
            Msg::Both => {
                if let Some(play) = self.both() {
                    self.speaker.play(cx, play, Msg::Sound);
                }
            }
            Msg::Next => {
                let tones: serde_json::Map<String, Value> = (1..=5u8)
                    .zip(self.by_tone())
                    .filter(|(_, (_, n))| *n > 0)
                    .map(|(t, (right, n))| (t.to_string(), json!({ "right": right, "items": n })))
                    .collect();
                if !self.run.next(cx, json!({ "tones": tones })) {
                    self.ask(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You hear a syllable. Press the tone it has. The voice changes every time.", Msg::Start)
                .mark(vx, "調", "ㄉㄧㄠˋ", "tone")
                .view(),
            Stage::Done => self.result(vx),
            Stage::Ask => self.question(),
            Stage::Told => self.answer(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask if self.speaker.on => "playing",
            Stage::Ask => "choosing",
            Stage::Told => "feedback",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), trials: self.trials.clone(), chosen: self.chosen, replays: self.speaker.plays })
    }

    fn animating(&self) -> bool {
        self.pen.moves()
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.pen.tick(cx.now);
    }
}

impl App {
    /// Who is speaking. A computer voice is always called one.
    fn who(&self) -> Node<Msg> {
        if self.speaker.failed {
            return self.speaker.voice();
        }
        let t = self.trial();
        let label = self.voices.speaker(&t.speaker).map_or("", |s| s.label.as_str());
        p(match (t.url.is_some(), self.speaker.source) {
            (true, None | Some(Source::Recording)) => format!("Recording: {label}"),
            (true, Some(Source::System)) => "The recording could not be played. This is your device's voice.".into(),
            (true, Some(Source::Computer)) => "The recording could not be played. This is a computer voice.".into(),
            (false, _) if label.to_lowercase().contains("computer") => label.to_string(),
            (false, _) => format!("Computer voice: {label}"),
        })
        .class("voice")
    }

    fn buttons(&self, told: bool) -> Node<Msg> {
        let mut list = options("The five tones", Msg::Pick).cols(5).chosen(self.chosen.map(|c| usize::from(c) - 1));
        for t in 1..=5u8 {
            let mark = match (told, self.trial().tone() == t, self.chosen == Some(t)) {
                (true, true, _) => "right",
                (true, false, true) => "yours",
                _ => "",
            };
            let face = span()
                .class("tone")
                .kid(draw::shape(&[t]))
                .kid(span().text(name(t)))
                .kid(when(!mark.is_empty(), || span().class("mark-word").hidden_from_readers().text(mark)));
            list = list.add(format!("{}, {}", name(t), does(t)), face);
        }
        if told {
            list = list.reveal(&[usize::from(self.trial().tone()) - 1]);
        }
        div().class("tones wide").kid(list.view())
    }

    fn question(&self) -> Node<Msg> {
        let word = self.trial().is_word();
        let ask = if word { "Which tone does the second syllable have?" } else { "Which tone do you hear?" };
        let empty = |gap: bool| span().class("cellbox").kid(span().class("cell").class_if(gap, "gap"));
        // Two squares for a word. The second one is the one that is asked about.
        let boxes = || span().class("cells small").role("img").aria("Two syllables, the second one is marked");
        let body = div()
            .class("scene")
            .kid(h2(ask).class("ask"))
            .kid(when(word, || boxes().kid(empty(false)).kid(empty(true))))
            .kid(self.speaker.button("Play the sound", Msg::Play))
            .kid(self.who())
            .kid(self.buttons(false));
        let slow = btn("Play slowly").class("btn").id("slow").key("slow").hotkey("s").on_click(Msg::Slow);
        scene(self.run.strip(), body, dock("Play it as often as you like.", vec![slow]))
    }

    /// What was said: the word in practice cells, or a syllable with a common word for it.
    fn said(&self, vx: &Vx) -> Node<Msg> {
        let t = self.trial();
        let syl = t.syls();
        let ruby = vx.ruby.always();
        if !t.w.is_empty() {
            let en = vx.env.gloss(&Tok::new(&t.w));
            return span().class("said word").kid(zh::cells(&t.w, &syl, ruby).class("small")).kid(span().class("en").text(en));
        }
        let read = draw::reading(&syl, ruby);
        span().class("said").kid(span().class("sound").text(read)).kid(match &self.example {
            Some(e) => {
                // The reading stands above, so it is not repeated beside the character.
                let word = zh::line(&[Tok::new(&e.w)]).ruby(Ruby::None).view(vx);
                span().class("en").text("as in ").kid(word).kid(span().text(e.en.clone()))
            }
            None => empty(),
        })
    }

    fn answer(&self, vx: &Vx) -> Node<Msg> {
        let t = self.trial();
        let (is, chosen) = (t.tone(), self.chosen.unwrap_or(t.tone()));
        let right = chosen == is;
        let yours = (!right).then(|| t.tones_with(chosen));
        let label = if right {
            format!("{} {}.", name(is), does(is))
        } else {
            format!("The sound: {} {}. Your answer: {} {}.", named(is), does(is), named(chosen), does(chosen))
        };
        let body = div()
            .class("scene")
            .kid(div().class("heard").kid(self.speaker.button("Play the sound", Msg::Play).class("small")).kid(self.said(vx)))
            .kid(draw::chart(&t.tones, yours.as_deref(), &self.pen).id("chart").aria(label))
            .kid(when(!right, || {
                // The description of the chart already says this.
                let key = div().class("legend").hidden_from_readers();
                key.kid(span().text("the sound")).kid(span().class("yours").text("your answer"))
            }))
            .kid(self.who())
            .kid(self.buttons(true));

        let mut v = verdict(right, if right { "Right" } else { "Not this one" });
        v = v.text(if right {
            format!("{} {}.", capital(&named(is)), does(is))
        } else {
            format!("This is {}: it {}. You chose {}, which {}.", named(is), does(is), named(chosen), does(chosen))
        });
        if self.both().is_some() {
            v = v.button(btn("Hear both tones").class("btn").id("both").key("both").hotkey("b").on_click(Msg::Both));
        }
        scene(self.run.strip(), body, v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view())
    }

    fn result(&self, vx: &Vx) -> Node<Msg> {
        let bars = (1..=5u8).zip(self.by_tone()).filter(|(_, (_, n))| *n > 0).map(|(t, (right, n))| {
            let part = right as f32 / n as f32;
            div()
                .kid(span().class("tone-name").kid(draw::shape(&[t])).kid(span().text(name(t))))
                .kid(span().class("track").hidden_from_readers().kid(el("i").style(format!("width:{:.0}%", part * 100.0))))
                .kid(span().class("num").text(format!("{right} of {n}")))
        });
        let mut seen = BTreeSet::new();
        let missed =
            self.trials.iter().zip(&self.run.marks).enumerate().filter(|(_, (t, m))| **m != Mark::Right && seen.insert(t.id.clone()));
        let rows = missed.map(|(i, (t, _))| {
            let read = t.syls().iter().map(Syl::pinyin).collect::<Vec<_>>().join(" ");
            let what = if t.w.is_empty() {
                span().class("sound").text(draw::reading(&t.syls(), vx.ruby.always()))
            } else {
                screen::word_row(vx, &t.w, &vx.env.gloss(&Tok::new(&t.w)))
            };
            span()
                .class("row grow")
                .kid(self.speaker.small(&format!("Play {read}"), Msg::Replay(i)))
                .kid(span().class("grow").kid(what))
                .kid(span().text(name(t.tone())))
        });
        end(&self.run, Msg::Start)
            .kid(div().class("wide").kid(h3("Right answers for each tone")).kid(div().class("bars tone-bars").id("by-tone").kids(bars)))
            .review("Listen to these again", rows.collect())
            .view()
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

ts_kit::applet!(App);
