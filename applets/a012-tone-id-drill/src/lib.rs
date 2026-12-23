pub mod trials;

use trials::Trial;
use ts_kit::prelude::*;

const SLOW: f32 = 0.65;
const SILENCE_IN_A_CLIP: f64 = 90.0;
const WAIT_FOR_THE_VOICE: f64 = 3000.0;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    voices: Vec<String>,
    chosen: Option<u8>,
    plays: u32,
}

pub struct App {
    pub pool: Vec<Trial>,
    pub run: Run,
    pub trials: Vec<Trial>,
    pub next: Vec<Trial>,
    pub chosen: Option<u8>,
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
    Pick(usize),
    Both,
    Row(usize),
    Next,
    LeaveOut,
}

fn label(tone: u8) -> String {
    if tone < 5 { format!("Tone {tone}") } else { "Neutral".into() }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

impl App {
    pub fn trial(&self) -> &Trial {
        &self.trials[self.run.at()]
    }
    pub fn pair(&self, t: &Trial, tone: u8) -> Option<&Trial> {
        self.pool.iter().find(|o| o.tone() == tone && t.differs_only_in_the_last_tone(o))
    }
    pub fn by_tone(&self) -> [(usize, usize); 5] {
        let mut out = [(0, 0); 5];
        for (t, mark) in self.trials.iter().zip(&self.run.marks) {
            let of = &mut out[usize::from(t.tone()) - 1];
            of.0 += usize::from(*mark == Mark::Right);
            of.1 += 1;
        }
        out
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let weak = trials::weakest_first(&cx.store, env.meta.slug, &mut cx.rng);
        let from: Vec<&Trial> = self.pool.iter().filter(|t| t.can_play(&env)).collect();
        self.next = trials::round(&from, &weak, &self.trials, &mut cx.rng);
        self.load(cx, &self.next);
    }
    fn load(&self, cx: &mut Cx<Msg>, of: &[Trial]) {
        let pairs = of.iter().flat_map(|t| (1..=5).filter_map(|tone| self.pair(t, tone)));
        cx.preload(of.iter().chain(pairs).map(Trial::clip));
    }
    fn say(&mut self, cx: &mut Cx<Msg>, i: usize, rate: f32) {
        if let Some(t) = self.trials.get(i).filter(|t| t.can_play(&cx.env)) {
            self.speaker.play(cx, Play::one(t.clip()).rate(rate), Msg::Sound);
        }
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.chosen = None;
        self.pen = tone::Pen::default();
        self.speaker.reset();
        self.say(cx, self.run.at(), 1.0);
    }
    fn draw(&mut self, cx: &Cx<Msg>, part: tone::Part, wait: f64) {
        if !cx.still {
            let ms = 200.0 + 150.0 * self.trial().syl.len() as f64;
            self.pen.draw(part, cx.now + wait, ms);
        }
    }
    fn answer(&mut self, chosen: u8, cx: &mut Cx<Msg>) {
        let t = self.trial().clone();
        let right = chosen == t.tone();
        self.chosen = Some(chosen);
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("opt-{}", chosen - 1));
        let r = Scored::new(&t.id).right(right).ms(ms).word(&t.w).skill(Skill::Tone).error((!right).then_some(ErrorType::Tone));
        let r = r.with("expected", t.tone()).with("chosen", chosen);
        cx.result(r.with("voice", t.voice.as_str()).with("replays", self.speaker.replays()));

        self.draw(cx, tone::Part::Sound, WAIT_FOR_THE_VOICE);
        self.speaker.play(cx, Play::one(t.clip()).after_the_answer(), Msg::Sound);
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 12,
        slug: "tone-id-drill",
        title: "Tone ID drill",
        how: "Listen and press the tone you hear. The line on each button shows the pitch of the voice: up is high, down is low. In words of two syllables, listen to the second one.",
        packs: &[],
        states: &["idle", "playing", "choosing", "feedback", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            pool: trials::pool(&cx.env)?,
            run: Run::default(),
            trials: vec![],
            next: vec![],
            chosen: None,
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
        app.load(cx, &app.trials);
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
            Msg::Pick(i) => {
                if self.run.stage == Stage::Ask {
                    self.answer(i as u8 + 1, cx);
                }
            }
            Msg::Both => {
                let t = self.trial();
                if let Some(o) = self.chosen.and_then(|c| self.pair(t, c)) {
                    let both = Play::many(vec![t.clip(), o.clip()]);
                    self.speaker.play(cx, both, Msg::Sound);
                }
            }
            Msg::LeaveOut => {
                self.run.record(Mark::Skip, cx.now);
                self.update(Msg::Next, cx);
            }
            Msg::Next => {
                let tones: serde_json::Map<String, Value> = (1..=5u8)
                    .zip(self.by_tone())
                    .filter(|(_, (_, items))| *items > 0)
                    .map(|(tone, (right, items))| (tone.to_string(), json!({ "right": right, "items": items })))
                    .collect();
                if self.run.next(cx, json!({ "tones": tones })) {
                    cx.hush();
                    self.chosen = None;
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
        let first = start("You hear a word. Press the tone of its last syllable. The voice changes with every question.", Msg::Start);
        let first = first.mark(vx, "調", "ㄉㄧㄠˋ", "tone");
        let first = if self.pool.is_empty() && vx.env.words.iter().any(|w| !w.audio.is_empty()) {
            first.closed(
                "No word in this list can be asked here. This drill needs recordings of words with one or two syllables whose last tone is clear and always the same.",
            )
        } else {
            first.needs_recordings(vx, self.pool.iter().any(|t| t.can_play(vx.env)))
        };
        first.view()
    }

    fn buttons(&self) -> Node<Msg> {
        let is = self.trial().tone();
        let mut list = options("The five tones", Msg::Pick).cols(5).chosen(self.chosen.map(|c| usize::from(c) - 1));
        for t in 1..=5u8 {
            let tag = match self.chosen {
                Some(_) if t == is => "Right",
                Some(c) if t == c => "Yours",
                _ => "",
            };
            let face = span()
                .class("tone")
                .kid(tone::shape(&[t], 48.0, 36.0))
                .kid(span().text(label(t)))
                .kid(when(!tag.is_empty(), || span().class("tag").hidden_from_readers().text(tag)));
            list = list.add(format!("{}, {}", label(t), tone::does(t)), face);
        }
        if self.chosen.is_some() {
            list = list.reveal(&[usize::from(is) - 1]);
        }
        div().class("tones wide").kid(list.view())
    }

    fn scene(&self, above: Node<Msg>, dock: Node<Msg>) -> Node<Msg> {
        let above = above.class("above").kid(self.speaker.problem());
        scene(self.run.strip(), div().class("scene top").kid(above).kid(self.buttons()), dock)
    }

    fn question(&self) -> Node<Msg> {
        let t = self.trial();
        let two = t.syl.len() == 2;
        let cell = |asked: bool| span().class("cellbox").kid(span().class("cell").class_if(asked, "gap"));
        let cells = || {
            let said = "Two syllables. The question is about the second one.";
            span().class("cells small").role("img").aria(said).kid(cell(false)).kid(cell(true))
        };
        let above = div()
            .kid(h2(if two { "Which tone does the second syllable have?" } else { "Which tone do you hear?" }).class("ask"))
            .kid(div().class("row mid").kid(self.speaker.button("Play the word", Some(Msg::Play))).kid(when(two, cells)))
            .kid(p("").class("voice").kid(zh::mixed(&format!("Voice: {}", t.voice))));
        let slow = btn("Play slowly").class("btn").id("slow").key("slow").hotkey("s").on_click(Msg::Slow);
        self.scene(above, dock("Play it as often as you like.", vec![slow]))
    }

    fn told(&self, vx: &Vx) -> Node<Msg> {
        let t = self.trial();
        let (is, chosen) = (t.tone(), self.chosen.unwrap_or(t.tone()));
        let (tones, mut yours) = (t.tones(), t.tones());
        if let Some(last) = yours.last_mut() {
            *last = chosen;
        }
        let chart = tone::chart(&tones).only_the_last().yours(&yours);
        let word = div()
            .class("prompt")
            .class_if(t.syl.len() == 1, "one")
            .kid(Speaker::default().small("Play the word", t.can_play(vx.env).then_some(Msg::Play)).hotkey("p"))
            .kid(zh::cells(&t.w, &t.syl, vx.ruby.always()).class("small"))
            .kid(span().class("en").text(t.en.clone()));
        let above = div().kid(word).kid(chart.view(&self.pen).id("chart")).kid(chart.legend("the right tone"));

        let mut v = if chosen == is {
            verdict(true, "Right").text(format!("{} {}.", capital(&tone::name(is)), tone::does(is)))
        } else {
            let said = |tone: u8| format!("{}, which {}", tone::name(tone), tone::does(tone));
            verdict(false, "Not this one").text(format!("This is {}. You chose {}.", said(is), said(chosen)))
        };
        if self.pair(t, chosen).is_some_and(|o| o.can_play(vx.env)) {
            v = v.button(btn("Hear both tones").class("btn").id("both").hotkey("b").on_click(Msg::Both));
        }
        self.scene(above, v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view())
    }

    fn result(&self, vx: &Vx) -> Node<Msg> {
        let bars = (1..=5u8).zip(self.by_tone()).filter(|(_, (_, n))| *n > 0).map(|(t, (right, n))| {
            div()
                .kid(span().class("name").kid(tone::shape(&[t], 40.0, 30.0)).kid(span().text(label(t))))
                .kid(span().class("track").hidden_from_readers().kid(el("i").style(format!("width:{}%", 100 * right / n))))
                .kid(span().class("num").text(format!("{right} of {n}")))
        });
        let missed = self.trials.iter().zip(&self.run.marks).enumerate().filter(|(_, (_, mark))| **mark != Mark::Right);
        let rows = missed.map(|(i, (t, _))| {
            let read: Vec<String> = t.syl.iter().map(Syl::pinyin).collect();
            let speaker = Speaker { on: self.speaker.on && self.row == Some(i), ..Speaker::default() };
            span()
                .class("row grow")
                .kid(speaker.small(&format!("Play {}", read.join(" ")), t.can_play(vx.env).then_some(Msg::Row(i))))
                .kid(screen::word_row(vx, &t.w, &t.en))
                .kid(span().text(label(t.tone())))
        });
        end(&self.run, Msg::Start)
            .kid(div().class("wide").kid(h3("Right answers for each tone")).kid(div().class("bars").id("by-tone").kids(bars)))
            .review("Listen to these again", rows.collect())
            .kid(self.speaker.problem())
            .view()
    }
}

ts_kit::applet!(App);
