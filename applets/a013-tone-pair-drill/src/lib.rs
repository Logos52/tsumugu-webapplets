pub mod words;

use ts_kit::prelude::*;
use words::{Pair, Trial};

const SLOW: f32 = 0.65;
const SILENCE_IN_A_CLIP: f64 = ts_kit::audio::clip::LEAD_MS;
const WAIT_FOR_THE_VOICE: f64 = 3000.0;
const DRAWING: f64 = 500.0;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    voices: Vec<String>,
    chosen: [Option<u8>; 2],
    plays: u32,
}

pub struct App {
    pub pool: Vec<Trial>,
    pub run: Run,
    pub trials: Vec<Trial>,
    pub next: Vec<Trial>,
    pub chosen: [Option<u8>; 2],
    pub speaker: Speaker,
    row: Option<usize>,
    pen: tone::Pen,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Play,
    Slow,
    Sound(Sound),
    Pick(usize, usize),
    Both,
    Row(usize),
    Next,
    LeaveOut,
}

fn label(tone: u8) -> String {
    if tone < 5 { format!("Tone {tone}") } else { "Neutral".into() }
}

fn both(p: Pair) -> String {
    let second = if p[1] < 5 { format!("tone {}", p[1]) } else { "the neutral tone".into() };
    format!("tone {}, then {second}", p[0])
}

impl App {
    pub fn trial(&self) -> &Trial {
        &self.trials[self.run.at()]
    }
    pub fn example(&self, p: Pair) -> Option<&Trial> {
        let voice = &self.trial().voice;
        let of = |same: bool| self.pool.iter().find(|t| t.pair == p && (!same || t.voice == *voice));
        of(true).or_else(|| of(false))
    }
    fn answer(&self) -> Option<Pair> {
        Some([self.chosen[0]?, self.chosen[1]?])
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record(&cx.store, env.meta.slug);
        let from: Vec<&Trial> = self.pool.iter().filter(|t| t.can_play(&env)).collect();
        self.next = words::round(&from, &past, &self.trials, &mut cx.rng);
        cx.preload(self.next.iter().map(Trial::clip));
    }
    fn say(&mut self, cx: &mut Cx<Msg>, i: usize, rate: f32) {
        if let Some(t) = self.trials.get(i).filter(|t| t.can_play(&cx.env)) {
            self.speaker.play(cx, Play::one(t.clip()).rate(rate), Msg::Sound);
        }
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.chosen = [None, None];
        self.pen = tone::Pen::default();
        self.speaker.reset();
        self.say(cx, self.run.at(), 1.0);
    }
    fn draw(&mut self, cx: &Cx<Msg>, part: tone::Part, wait: f64) {
        if !cx.still {
            self.pen.draw(part, cx.now + wait, DRAWING);
        }
    }
    fn judge(&mut self, chosen: Pair, cx: &mut Cx<Msg>) {
        let t = self.trial().clone();
        let right = chosen == t.pair;
        let at = if chosen[1] == t.pair[1] { format!("one-{}", chosen[0] - 1) } else { format!("two-{}", chosen[1] - 1) };
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &at);
        let r = Scored::new(&t.id).right(right).ms(ms).word(&t.w).skill(Skill::Tone).error((!right).then_some(ErrorType::Tone));
        let r = r.with("expected", t.pair).with("chosen", chosen);
        cx.result(r.with("voice", t.voice.as_str()).with("replays", self.speaker.replays()));
        cx.preload(self.example(chosen).filter(|_| !right).map(Trial::clip));

        self.draw(cx, tone::Part::Sound, WAIT_FOR_THE_VOICE);
        self.speaker.play(cx, Play::one(t.clip()).after_the_answer(), Msg::Sound);
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 13,
        slug: "tone-pair-drill",
        title: "Which two tones?",
        how: "Listen to a word of two syllables and press the tone of each. The line on each button shows the pitch of the voice: up is high, down is low. The voice changes with every question.",
        packs: &[],
        states: &["idle", "playing", "choosing", "feedback", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            pool: words::pool(&cx.env),
            run: Run::default(),
            trials: vec![],
            next: vec![],
            chosen: [None, None],
            speaker: Speaker::default(),
            row: None,
            pen: tone::Pen::default(),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            let find = |(id, voice): (&String, &String)| app.pool.iter().find(|t| t.id == *id && t.voice == *voice).cloned();
            let trials: Vec<Trial> = s.run.ids.iter().zip(&s.voices).filter_map(find).collect();
            if trials.len() == s.run.ids.len() {
                (app.run, app.trials, app.chosen, app.speaker.plays) = (s.run, trials, s.chosen, s.plays);
                app.run.resume(cx.now);
            }
        }
        if matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        cx.preload(app.trials.iter().map(Trial::clip));
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let env = cx.env.clone();
                if self.next.is_empty() || !self.next.iter().all(|t| t.can_play(&env)) {
                    self.prepare(cx);
                }
                self.trials = std::mem::take(&mut self.next);
                self.run = Run::default();
                if !self.trials.is_empty() {
                    self.run = Run::start(self.trials.iter().map(|t| t.id.clone()).collect(), cx.now);
                    self.ask(cx);
                }
            }
            Msg::Play => self.say(cx, self.run.at(), 1.0),
            Msg::Slow => self.say(cx, self.run.at(), SLOW),
            Msg::Row(i) => {
                self.row = Some(i);
                self.say(cx, i, 1.0);
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
                match s {
                    Sound::At(0) if self.run.stage == Stage::Told => self.draw(cx, tone::Part::Sound, SILENCE_IN_A_CLIP),
                    Sound::At(_) if self.run.stage == Stage::Told => self.draw(cx, tone::Part::Yours, SILENCE_IN_A_CLIP),
                    Sound::Failed(_) => self.pen = tone::Pen::default(),
                    _ => {}
                }
            }
            Msg::Pick(syllable, i) => {
                if self.run.stage == Stage::Ask {
                    self.chosen[syllable] = Some(i as u8 + 1);
                    match self.answer() {
                        Some(chosen) => self.judge(chosen, cx),
                        None => cx.sfx(Sfx::Tap),
                    }
                }
            }
            Msg::Both => {
                let other = self.answer().and_then(|p| self.example(p)).map(Trial::clip);
                if let Some(other) = other {
                    let both = Play::many(vec![self.trial().clip(), other]);
                    self.speaker.play(cx, both, Msg::Sound);
                }
            }
            Msg::LeaveOut => {
                self.run.record(Mark::Skip, cx.now);
                self.update(Msg::Next, cx);
            }
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    cx.hush();
                    self.chosen = [None, None];
                    self.row = None;
                    self.speaker.reset();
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
            Stage::Done => self.result(vx),
            Stage::Ask if !self.trial().can_play(vx.env) => screen::out_of_reach(vx, self.run.strip(), Msg::LeaveOut),
            Stage::Ask => self.question(),
            Stage::Told => self.told(vx),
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
        let voices = self.trials.iter().map(|t| t.voice.clone()).collect();
        json!(Saved { run: self.run.clone(), voices, chosen: self.chosen, plays: self.speaker.plays })
    }

    fn animating(&self) -> bool {
        self.pen.moves()
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.pen.tick(cx.now);
    }
}

impl App {
    fn first(&self, vx: &Vx) -> Node<Msg> {
        let first = start("You hear a word of two syllables. Press the tone of each.", Msg::Start).sign("tones");
        let first = if self.pool.is_empty() && vx.env.words.iter().any(|w| !w.audio.is_empty()) {
            first.closed(
                "No word in this list can be asked here. This drill needs recordings of words of two syllables whose tones are clear.",
            )
        } else {
            first.needs_recordings(vx, self.pool.iter().any(|t| t.can_play(vx.env)))
        };
        first.view()
    }

    fn row(&self, syllable: usize) -> Node<Msg> {
        let (id, name, tones) = [("one", "First syllable", 4), ("two", "Second syllable", 5)][syllable];
        let chosen = self.chosen[syllable];
        let first_open = if self.chosen[0].is_none() { 0 } else { 1 };
        let mut list = options(name, move |i| Msg::Pick(syllable, i)).cols(5).id(id).keys(syllable == first_open);
        list = list.chosen(chosen.map(|t| usize::from(t) - 1));
        for t in 1..=tones {
            let face = span().class("tone").kid(tone::shape(&[t], 48.0, 32.0)).kid(span().text(label(t)));
            list = list.add(format!("{name}: {}, {}", label(t), tone::does(t)), face);
        }
        if self.run.stage == Stage::Told {
            list = list.reveal(&[usize::from(self.trial().pair[syllable]) - 1]);
        }
        list.view()
    }

    fn scene(&self, above: Node<Msg>, dock: Node<Msg>) -> Node<Msg> {
        let above = above.class("above").kid(self.speaker.problem());
        let part = |s: &'static str| p(s).class("part").hidden_from_readers();
        let tones =
            div().class("tones both wide").kid(part("First syllable")).kid(self.row(0)).kid(part("Second syllable")).kid(self.row(1));
        scene(self.run.strip(), div().class("scene top").kid(above).kid(tones), dock)
    }

    fn question(&self) -> Node<Msg> {
        let above = div().kid(h2("Which two tones do you hear?").class("ask")).kid(self.speaker.button("Play the word", Some(Msg::Play)));
        let slow = btn("Play slowly").class("btn").id("slow").key("slow").hotkey("s").on_click(Msg::Slow);
        self.scene(above, dock("Play it as often as you like.", vec![slow]))
    }

    fn told(&self, vx: &Vx) -> Node<Msg> {
        let t = self.trial();
        let chosen = self.answer().unwrap_or(t.pair);
        let chart = tone::chart(&t.pair).yours(&chosen);
        let word = div()
            .class("prompt")
            .kid(Speaker::default().small("Play the word", t.can_play(vx.env).then_some(Msg::Play)).hotkey("p"))
            .kid(zh::cells(&t.w, &t.syl, vx.ruby.always()).class("small"))
            .kid(span().class("en").text(t.en.clone()));
        let above = div().kid(word).kid(chart.view(&self.pen).id("chart")).kid(chart.legend("the right tones"));

        let v = if chosen == t.pair {
            let is = both(t.pair);
            verdict(true, "Right").text(format!("{}{}.", is[..1].to_uppercase(), &is[1..]))
        } else {
            let head = match (chosen[0] == t.pair[0], chosen[1] == t.pair[1]) {
                (true, _) => "The first tone is right",
                (_, true) => "The second tone is right",
                _ => "Not these two",
            };
            let v = verdict(false, head).text(format!("This is {}.", both(t.pair)));
            match self.example(chosen) {
                Some(o) => {
                    let said = p("Your answer sounds like ").kid(zh::chars(&o.w, &o.syl, vx.ruby.always()).zh()).kid(text("."));
                    let v = v.kid(said);
                    if o.can_play(vx.env) {
                        v.button(btn("Hear both words").class("btn").id("both").hotkey("b").on_click(Msg::Both))
                    } else {
                        v
                    }
                }
                None => v,
            }
        };
        self.scene(above, v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view())
    }

    fn result(&self, vx: &Vx) -> Node<Msg> {
        let missed = self.trials.iter().zip(&self.run.marks).enumerate().filter(|(_, (_, mark))| **mark != Mark::Right);
        let rows = missed.map(|(i, (t, _))| {
            let read: Vec<String> = t.syl.iter().map(Syl::pinyin).collect();
            let speaker = Speaker { on: self.speaker.on && self.row == Some(i), ..Speaker::default() };
            span()
                .class("row grow")
                .kid(speaker.small(&format!("Play {}", read.join(" ")), t.can_play(vx.env).then_some(Msg::Row(i))))
                .kid(screen::word_row(vx, &t.w, &t.en))
        });
        end(&self.run, Msg::Start).review("Listen to these again", rows.collect()).kid(self.speaker.problem()).view()
    }
}

ts_kit::applet!(App);
