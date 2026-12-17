//! Tone-pair drill: hear a word of two syllables and pick its two tones from a grid. The
//! answer is the pair that is spoken. Where the dictionary has another tone, the result shows
//! both and the rule.

mod draw;
pub mod words;

use draw::{Pen, Stroke};
use ts_kit::lang::sandhi::Rule;
use ts_kit::prelude::*;
use words::{Entry, Pair, Trial, Words, computer_voice, label};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    trials: Vec<Trial>,
    first: Option<u8>,
    chosen: Option<Pair>,
    replays: u32,
}

pub struct App {
    pub words: Words,
    pub run: Run,
    /// The questions of this round, one for each item of `run`.
    pub trials: Vec<Trial>,
    /// The row that was picked with its button or a number key.
    pub first: Option<u8>,
    pub chosen: Option<Pair>,
    pub speaker: Speaker,
    /// The cell of the grid that the Tab key reaches. The arrow keys move it.
    cursor: Pair,
    pen: Pen,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Play,
    Slow,
    Sound(Sound),
    /// Picks the row of a first tone, or lets it go again.
    First(u8),
    Move(Pair),
    Pick(Pair),
    Both,
    /// Play a word from the last screen.
    Replay(usize),
    Next,
}

impl App {
    pub fn trial(&self) -> &Trial {
        &self.trials[self.run.at()]
    }
    pub fn entry(&self) -> &Entry {
        self.words.get(&self.trial().w).expect("init and round take only known words")
    }
    /// How to play a trial, with its own tones or with others.
    fn sound(&self, t: &Trial, tones: Option<Pair>) -> Option<Play> {
        let e = self.words.get(&t.w)?;
        let syl = e.syl.iter().map(|s| s.base.clone()).zip(tones.unwrap_or(e.spoken)).collect();
        let play = Play::one(Clip { text: e.w.clone(), syl, url: t.url.clone() });
        Some(match computer_voice(&t.speaker) {
            Some(n) if t.url.is_none() => play.voice(Voice::Computer(n)),
            _ => play,
        })
    }
    /// The word, then the same syllables with the tones that were chosen. Only a computer
    /// voice can say a word with other tones.
    fn both(&self) -> Option<Play> {
        let t = self.trial();
        let chosen = self.chosen.filter(|c| *c != self.entry().spoken)?;
        computer_voice(&t.speaker).filter(|_| t.url.is_none())?;
        let (a, b) = (self.sound(t, None)?, self.sound(t, Some(chosen))?);
        Some(Play { voice: a.voice, ..Play::many([a.clips, b.clips].concat()) })
    }
    fn say(&mut self, cx: &mut Cx<Msg>, i: usize, rate: f32) {
        let Some(play) = self.trials.get(i).and_then(|t| self.sound(t, None)) else { return };
        self.speaker.play(cx, play.rate(rate), Msg::Sound);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        (self.first, self.chosen) = (None, None);
        self.cursor = [1, 1];
        self.pen = Pen::default();
        self.speaker = Speaker::default();
        self.say(cx, self.run.at(), 1.0);
    }
}

fn cell_id(p: Pair) -> String {
    format!("pair-{}", label(p))
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 13,
        slug: "tone-pair-drill",
        title: "Tone-pair drill",
        how: "Listen to the word and press the two tones you hear: 3-4 means tone 3 and then tone 4, and 5 is the neutral tone. Some tones change when a word is spoken, so answer what you hear and not what the dictionary says. With the keyboard, press the number of the first tone and then the number of the second.",
        packs: &["sounds", "tones"],
        states: &["idle", "playing", "choosing", "feedback", "done", "error"],
        note: "The computer voices are made on your device. They show the tones clearly, but they do not sound like a person.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            words: Words::new(&cx.env)?,
            run: Run::default(),
            trials: vec![],
            first: None,
            chosen: None,
            speaker: Speaker::default(),
            cursor: [1, 1],
            pen: Pen::default(),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.trials.len() == s.run.ids.len()
            && s.trials.iter().all(|t| app.words.has(t))
        {
            (app.run, app.trials, app.first, app.chosen) = (s.run, s.trials, s.first, s.chosen);
            app.speaker.plays = s.replays;
            app.run.resume(cx.now);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let past = pick::record(&cx.store, cx.env.meta.slug);
                self.trials = self.words.round(&mut cx.rng, &past);
                let ids = self.trials.iter().filter_map(|t| self.words.get(&t.w)).map(|e| e.id.clone()).collect();
                self.run = Run::start(ids, cx.now);
                self.ask(cx);
            }
            Msg::Play => self.say(cx, self.run.at(), 1.0),
            Msg::Slow => self.say(cx, self.run.at(), 0.65),
            Msg::Replay(i) => self.say(cx, i, 1.0),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
                // After the answer, the curve is drawn while the voice speaks.
                if let (Sound::At(i), Stage::Told, false) = (&s, self.run.stage, cx.still) {
                    self.pen.draw(if *i == 0 { Stroke::Spoken } else { Stroke::Yours }, cx.now, 800.0);
                }
            }
            Msg::First(t) => {
                self.first = if self.first == Some(t) { None } else { Some(t) };
                cx.sfx(Sfx::Tap);
            }
            Msg::Move(p) => {
                self.cursor = p;
                cx.focus(cell_id(p));
            }
            Msg::Pick(p) => {
                if self.run.stage != Stage::Ask {
                    return;
                }
                self.chosen = Some(p);
                self.first = None;
                let e = self.entry().clone();
                let right = p == e.spoken;
                let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &cell_id(p));
                let mut r = Scored::new(&e.id).right(right).ms(ms).word(&e.w).skill(Skill::Tone);
                if !right {
                    r = r.error(ErrorType::Tone);
                }
                r = r.with("expected", label(e.spoken)).with("chosen", label(p)).with("dictionary", label(e.citation));
                cx.result(r.with("replays", self.speaker.replays()));
                cx.hush();
                self.speaker.on = false;
                if !cx.still {
                    let (how, ms) = if e.rule.is_some() { (Stroke::Bend, 700.0) } else { (Stroke::Spoken, 380.0) };
                    self.pen.draw(how, cx.now, ms);
                }
            }
            Msg::Both => {
                if let Some(play) = self.both() {
                    self.speaker.play(cx, play, Msg::Sound);
                }
            }
            Msg::Next => {
                if !self.run.next(cx, json!({})) {
                    self.ask(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You hear a word of two syllables. Find its two tones in the grid.", Msg::Start)
                .mark(vx, "雙", "ㄕㄨㄤ", "two")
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
        json!(Saved {
            run: self.run.clone(),
            trials: self.trials.clone(),
            first: self.first,
            chosen: self.chosen,
            replays: self.speaker.plays
        })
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
        let t = self.trial();
        if self.speaker.failed || t.speaker.is_empty() {
            return self.speaker.voice();
        }
        let label = self.words.voices.iter().find(|v| v.id == t.speaker).map_or("", |v| v.label.as_str());
        p(match (t.url.is_some(), self.speaker.source) {
            (true, None | Some(Source::Recording)) => format!("Recording: {}", t.speaker),
            (true, Some(Source::System)) => "The recording could not be played. This is your device's voice.".into(),
            (true, Some(Source::Computer)) => "The recording could not be played. This is a computer voice.".into(),
            (false, _) if label.to_lowercase().contains("computer") => label.to_string(),
            (false, _) => format!("Computer voice: {label}"),
        })
        .class("voice")
    }

    /// All pairs: the first tone chooses the row, the second the column.
    fn grid(&self) -> Node<Msg> {
        let told = self.run.stage == Stage::Told;
        let answer = told.then(|| self.entry().spoken);
        let mut out = div().class("pairs").class_if(told, "told").role("group").aria("Pairs of tones");
        if !told {
            let heads = ["-1", "-2", "-3", "-4", "-5"];
            out = out.kid(span().class("head").hidden_from_readers()).kids(
                heads.map(|h| span().class("head").hidden_from_readers().kid(span().text(h)).kid(when(h == "-5", || small("neutral")))),
            );
        }
        for a in 1..=4u8 {
            let on = self.first == Some(a);
            if !told {
                let key = match self.first {
                    None => a.to_string(),
                    Some(_) if on => "Backspace".into(),
                    Some(_) => String::new(),
                };
                let head = button().class("head").class_if(on, "on").id(format!("first-{a}")).aria(format!("First tone {a}"));
                let head = head.attr("aria-pressed", if on { "true" } else { "false" }).attr_if(!key.is_empty(), "data-hotkey", key);
                out = out.kid(head.kid(span().text(format!("{a}-"))).on_click(Msg::First(a)));
            }
            out = out.kids((1..=5u8).map(|b| self.cell([a, b], answer)));
        }
        out
    }

    fn cell(&self, p: Pair, answer: Option<Pair>) -> Node<Msg> {
        let (is, mine) = (answer == Some(p), self.chosen == Some(p));
        let (class, word) = match (answer.is_some(), is, mine) {
            (true, true, true) => ("right", "Right"),
            (true, true, false) => ("right", "Right answer"),
            (true, false, true) => ("wrong", "Your answer"),
            (true, false, false) => ("dim", ""),
            _ => ("", ""),
        };
        let name = if word.is_empty() { label(p) } else { format!("{}. {word}", label(p)) };
        button()
            .class("pair-cell")
            .class(class)
            .class_if(self.first == Some(p[0]), "row-on")
            .class_if(self.first.is_some_and(|f| f != p[0]), "row-off")
            .id(cell_id(p))
            .aria(name)
            .disabled(answer.is_some())
            .attr("tabindex", if self.cursor == p { "0" } else { "-1" })
            .attr_if(self.first == Some(p[0]), "data-hotkey", p[1].to_string())
            .kid(draw::shape(p))
            .kid(span().text(label(p)))
            .kid(when(is || mine, || icon(if is { "check" } else { "cross" }).class("sign")))
            .on_click(Msg::Pick(p))
            .on_key(move |e| {
                let [a, b] = p;
                let to = match e.key.as_str() {
                    "ArrowLeft" => [a, b.max(2) - 1],
                    "ArrowRight" => [a, b.min(4) + 1],
                    "ArrowUp" => [a.max(2) - 1, b],
                    "ArrowDown" => [a.min(3) + 1, b],
                    _ => return None,
                };
                Some(Msg::Move(to))
            })
    }

    fn question(&self) -> Node<Msg> {
        let top = div()
            .class("top")
            .kid(self.speaker.button("Play the word", Msg::Play))
            .kid(div().kid(h2("Which two tones do you hear?").class("ask")).kid(self.who()));
        let note = match self.first {
            Some(a) => format!("First tone: {a}. Now press the second."),
            None => "5 is the neutral tone.".to_string(),
        };
        let slow = btn("Play slowly").class("btn").id("slow").key("slow").hotkey("s").on_click(Msg::Slow);
        scene(self.run.strip(), div().class("scene").kid(top).kid(self.grid()), dock(note, vec![slow]))
    }

    fn answer(&self, vx: &Vx) -> Node<Msg> {
        let e = self.entry();
        let chosen = self.chosen.unwrap_or(e.spoken);
        let right = chosen == e.spoken;
        let before = e.rule.map(|_| e.citation);
        let yours = (!right && before != Some(chosen)).then_some(chosen);
        let mut about = format!("The word is spoken with the tones {}.", label(e.spoken));
        if before.is_some() {
            about += &format!(" The dictionary tones {} are drawn with grey dashes.", label(e.citation));
        }
        if yours.is_some() {
            about += &format!(" Your answer {} is drawn with red dashes.", label(chosen));
        }
        let top = div()
            .class("row mid")
            .kid(self.speaker.button("Play the word", Msg::Play).class("small"))
            .kid(zh::cells(&e.w, &e.syl, vx.ruby.always()).class("small"))
            .kid(span().class("en").text(e.en.clone()));
        let body = div()
            .class("scene tight")
            .kid(top)
            .kid(draw::chart(e.spoken, before, yours, &self.pen).id("chart").aria(about))
            .kid(when(before.is_some() || yours.is_some(), || {
                // The description of the chart already says this.
                div()
                    .class("legend")
                    .hidden_from_readers()
                    .kid(span().text("spoken"))
                    .kid(when(before.is_some(), || span().class("dictionary").text("dictionary")))
                    .kid(when(yours.is_some(), || span().class("yours").text("your answer")))
            }))
            .kid(self.who())
            .kid(self.grid());

        let head = if right { "Right".to_string() } else { format!("Not this one. You chose {}.", label(chosen)) };
        let mut v = verdict(right, head);
        v = match e.rule {
            Some(rule) => v.kid(tones_table(e)).kid(why(rule, e)),
            None => v.text(format!("The tones are {}, as in the dictionary.", label(e.spoken))),
        };
        if self.both().is_some() {
            v = v.button(btn("Hear both").class("btn").id("both").key("both").hotkey("b").on_click(Msg::Both));
        }
        scene(self.run.strip(), body, v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view())
    }

    fn result(&self, vx: &Vx) -> Node<Msg> {
        let missed = self.trials.iter().zip(&self.run.marks).enumerate().filter(|(_, (_, m))| **m != Mark::Right);
        let rows = missed.filter_map(|(i, (t, _))| {
            let e = self.words.get(&t.w)?;
            let read = e.syl.iter().map(Syl::pinyin).collect::<Vec<_>>().join(" ");
            Some(
                span()
                    .class("row grow")
                    .kid(self.speaker.small(&format!("Play {read}"), Msg::Replay(i)))
                    .kid(screen::word_row(vx, &e.w, &e.en))
                    .kid(span().class("spoken").kid(draw::shape(e.spoken)).kid(span().text(label(e.spoken)))),
            )
        });
        end(&self.run, Msg::Start).review("Listen to these again", rows.collect()).view()
    }
}

/// Dictionary tones above spoken tones.
fn tones_table(e: &Entry) -> Node<Msg> {
    let row = |what: &'static str, p: Pair| div().kid(el("dt").text(what)).kid(el("dd").text(label(p)));
    el("dl").class("both-tones").kid(row("Dictionary tones", e.citation)).kid(row("Spoken tones", e.spoken))
}

/// The rule behind a change of tone.
fn why(rule: Rule, e: &Entry) -> Node<Msg> {
    let word = |w: &'static str, en: &str| p("").kid(span().zh().text(w)).kid(text(format!(" ({en}) ")));
    match rule {
        Rule::ThirdThird => p("A third tone before another third tone is spoken as tone 2."),
        Rule::Yi if e.spoken == [2, 5] => word("一", "one")
            .kid(text("is spoken with tone 2 before tone 4. The second syllable comes from tone 4 and has become neutral.")),
        Rule::Yi if e.spoken[0] == 2 => word("一", "one").kid(text("is spoken with tone 2 before tone 4.")),
        Rule::Yi => word("一", "one").kid(text("is spoken with tone 4 before tones 1, 2 and 3.")),
        Rule::Bu => word("不", "not").kid(text("is spoken with tone 2 before tone 4.")),
    }
}

ts_kit::applet!(App);
