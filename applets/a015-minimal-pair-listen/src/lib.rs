//! Minimal-pair listen: two words that differ in one tone or one first sound. The learner
//! hears one and says which. After the answer both can be played one after the other, and the
//! card of the word that sounds rises.

pub mod pairs;

use pairs::{Pair, Trial, kind};
use ts_kit::audio::contour;
use ts_kit::prelude::*;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    trials: Vec<Trial>,
    chosen: Option<usize>,
    replays: u32,
}

pub struct App {
    pub pairs: Vec<Pair>,
    pub run: Run,
    /// The questions of this round, one for each item of `run`.
    pub trials: Vec<Trial>,
    /// 0 is the card on the left, 1 the card on the right.
    pub chosen: Option<usize>,
    pub speaker: Speaker,
    /// Both words are being played, one after the other.
    comparing: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Play,
    Slow,
    Sound(Sound),
    Pick(usize),
    Both,
    /// Play both words of a pair from the last screen.
    Replay(usize),
    Next,
}

impl App {
    pub fn trial(&self) -> &Trial {
        &self.trials[self.run.at()]
    }
    fn pair_of(&self, t: &Trial) -> &Pair {
        self.pairs.iter().find(|p| p.id == t.pair).expect("init and round take only known pairs")
    }
    pub fn pair(&self) -> &Pair {
        self.pair_of(self.trial())
    }
    /// Which word of the pair is on the card at `place`.
    fn side(&self, place: usize) -> usize {
        (self.trial().left + place) % 2
    }
    fn say(&mut self, cx: &mut Cx<Msg>, rate: f32) {
        let clip = self.pair().of[self.side(self.trial().answer)].clip(&cx.env);
        self.comparing = false;
        self.speaker.play(cx, Play::one(clip).rate(rate), Msg::Sound);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.chosen = None;
        self.speaker.reset();
        self.say(cx, 1.0);
    }
    /// The left word, then the right word.
    fn both(&mut self, cx: &mut Cx<Msg>, t: &Trial) {
        let p = self.pair_of(t);
        let clips = [t.left, 1 - t.left].map(|i| p.of[i].clip(&cx.env)).to_vec();
        self.speaker.play(cx, Play::many(clips), Msg::Sound);
    }
    /// Right answers and all answers for each kind of contrast, in the order of the pack.
    pub fn by_kind(&self) -> Vec<(String, usize, usize)> {
        let mut out: Vec<(String, usize, usize)> = Vec::new();
        for p in &self.pairs {
            if out.iter().all(|o| o.0 != p.contrast) {
                out.push((p.contrast.clone(), 0, 0));
            }
        }
        for (t, m) in self.trials.iter().zip(&self.run.marks) {
            let of = &self.pair_of(t).contrast;
            if let Some(o) = out.iter_mut().find(|o| o.0 == *of) {
                o.1 += usize::from(*m == Mark::Right);
                o.2 += 1;
            }
        }
        out.retain(|o| o.2 > 0);
        out
    }
}

/// How each pair went so far: right answers minus twice the wrong ones, over the last five.
fn record(store: &Store, applet: &str) -> BTreeMap<String, i32> {
    let mut out: BTreeMap<String, Vec<i32>> = BTreeMap::new();
    for r in store.log().iter().filter(|r| r.applet == applet) {
        out.entry(r.item_id.clone()).or_default().push(if r.correct == Some(true) { 1 } else { -2 });
    }
    out.into_iter().map(|(id, v)| (id, v.iter().rev().take(5).sum())).collect()
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 15,
        slug: "minimal-pair-listen",
        title: "Minimal-pair listen",
        how: "You see two words that differ in one tone or in their first sound. Listen and press the word you hear. After your answer you can play both words one after the other.",
        packs: &["sounds"],
        states: &["idle", "playing", "choosing", "feedback", "done", "error"],
        note: "Many speakers in Taiwan say zh, ch and sh like z, c and s in everyday speech. In those pairs, do not expect to hear a difference from every speaker.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            pairs: pairs::load(&cx.env)?,
            run: Run::default(),
            trials: vec![],
            chosen: None,
            speaker: Speaker::default(),
            comparing: false,
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.trials.len() == s.run.ids.len()
            && s.trials.iter().all(|t| t.left < 2 && t.answer < 2 && app.pairs.iter().any(|p| p.id == t.pair))
        {
            (app.run, app.trials, app.chosen) = (s.run, s.trials, s.chosen);
            app.speaker.plays = s.replays;
            app.run.resume(cx.now);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let past = record(&cx.store, cx.env.meta.slug);
                self.trials = pairs::round(&self.pairs, &past, &mut cx.rng);
                self.run = Run::start(self.trials.iter().map(|t| t.pair.clone()).collect(), cx.now);
                self.ask(cx);
            }
            Msg::Play => self.say(cx, 1.0),
            Msg::Slow => self.say(cx, 0.65),
            Msg::Sound(s) => {
                if self.speaker.hear(&s) {
                    self.comparing = false;
                }
            }
            Msg::Pick(i) => {
                if self.run.stage != Stage::Ask {
                    return;
                }
                let answer = self.trial().answer;
                let right = i == answer;
                self.chosen = Some(i);
                let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("opt-{i}"));
                let p = self.pair();
                let (said, picked) = (&p.of[self.side(answer)].w, &p.of[self.side(i)].w);
                let skill = if p.is_tone() { Skill::Tone } else { Skill::Listen };
                let mut r = Scored::new(&p.id).right(right).ms(ms).word(said).skill(skill);
                r = r.with("contrast", p.contrast.as_str()).with("chosen", picked.as_str()).with("expected", said.as_str());
                if !right {
                    r = r.error(if p.is_tone() { ErrorType::Tone } else { ErrorType::Syllable });
                }
                cx.result(r.with("replays", self.speaker.replays()));
                cx.hush();
                self.speaker.on = false;
            }
            Msg::Both => {
                let t = self.trial().clone();
                self.both(cx, &t);
                self.comparing = true;
            }
            Msg::Replay(i) => {
                if let Some(t) = self.trials.get(i).cloned() {
                    self.both(cx, &t);
                }
            }
            Msg::Next => {
                let kinds: serde_json::Map<String, Value> =
                    self.by_kind().into_iter().map(|(k, right, n)| (k, json!({ "right": right, "items": n }))).collect();
                self.comparing = false;
                if !self.run.next(cx, json!({ "contrasts": kinds })) {
                    self.ask(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You see two words that sound nearly the same and hear one of them. Press the one you hear.", Msg::Start)
                .mark(vx, "辨", "ㄅㄧㄢˋ", "tell apart")
                .view(),
            Stage::Done => self.result(vx),
            stage => self.question(vx, stage == Stage::Told),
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
}

/// The tones of a word as a line, high or low.
fn shape(tones: &[u8]) -> Node<Msg> {
    let w = 44.0 * tones.len() as f32;
    let line = |s: contour::Segment| {
        let at = s.pts.iter().map(|[x, y]| {
            let x = s.start + (x - s.start) * if tones.len() > 1 { 0.9 } else { 1.0 };
            format!("{:.1} {:.1}", 4.0 + x * (w - 8.0), 30.0 - (y - 1.0) * 6.5)
        });
        format!("M{}", at.collect::<Vec<_>>().join("L"))
    };
    let d: String = contour::word(tones).into_iter().map(line).collect();
    svg(w, 34.0).class("shape").style(format!("width:{w}px")).hidden_from_readers().kid(sv("path").attr("d", d))
}

impl App {
    /// The two words as cards. After the answer each card says what sets its word apart.
    fn cards(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let p = self.pair();
        let mut list = options("The two words", Msg::Pick).chosen(self.chosen);
        for place in 0..2 {
            let side = self.side(place);
            let s = &p.of[side];
            let sounds = self.comparing && self.speaker.on && self.speaker.clip == place;
            let ruby = if told { vx.ruby.always() } else { vx.ruby };
            let cells = zh::cells(&s.w, &s.syl, ruby).class_if(s.syl.len() > 1, "two");
            let sign = p.sign(side, ruby);
            let mut name = format!("{}, {}", s.w, s.en);
            if told {
                name += &format!(", {sign}");
            }
            let face = span()
                .class("card-word")
                .class_if(sounds, "sounds")
                .kid(cells)
                .kid(span().class("en").hidden_from_readers().text(s.en.clone()))
                .kid(when(told, || {
                    span()
                        .class("sign")
                        .hidden_from_readers()
                        .kid(when(!p.same_tones(), || shape(&s.spoken)))
                        .kid(span().text(sign.clone()))
                }));
            list = list.add(name, face);
        }
        if told {
            list = list.reveal(&[self.trial().answer]);
        }
        div().class("two-words wide").kid(list.view())
    }

    fn question(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let body = div()
            .class("scene")
            .kid(h2("Which word do you hear?").class("ask"))
            .kid(self.speaker.button("Play the word", Msg::Play))
            .kid(self.speaker.voice())
            .kid(self.cards(vx, told));
        let slow = || btn("Play slowly").class("btn").id("slow").key("slow").hotkey("s").on_click(Msg::Slow);
        scene(self.run.strip(), body, if told { self.verdict(vx) } else { dock("Play it as often as you like.", vec![slow()]) })
    }

    fn verdict(&self, vx: &Vx) -> Node<Msg> {
        let p = self.pair();
        let right = self.chosen == Some(self.trial().answer);
        let side = self.side(self.trial().answer);
        let said = &p.of[side];
        let what = match (p.is_tone(), p.same_tones()) {
            (true, _) if said.syl.iter().zip(&p.of[1 - side].syl).filter(|(a, b)| a.tone != b.tone).count() > 1 => {
                "Only the tones are different.".to_string()
            }
            (true, _) => "Only the tone is different.".to_string(),
            (false, true) => format!("Only the first sound is different: {}.", kind(&p.contrast)),
            (false, false) => format!("The first sound and the tone are different: {}.", kind(&p.contrast)),
        };
        let mut v = verdict(right, if right { "Right" } else { "Not this one" }).kid(screen::word_row(vx, &said.w, &said.en));
        v = v.text(what);
        if let Some(n) = &p.note {
            v = v.kid(note(n));
        }
        v.button(btn("Hear both words").class("btn").id("both").key("both").hotkey("b").on_click(Msg::Both))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next)
            .view()
    }

    fn result(&self, vx: &Vx) -> Node<Msg> {
        let bars = self.by_kind().into_iter().map(|(k, right, n)| {
            let part = right as f32 / n as f32;
            div()
                .kid(span().text(kind(&k)))
                .kid(span().class("track").hidden_from_readers().kid(el("i").style(format!("width:{:.0}%", part * 100.0))))
                .kid(span().class("num").text(format!("{right} of {n}")))
        });
        let missed = self.trials.iter().zip(&self.run.marks).enumerate().filter(|(_, (_, m))| **m != Mark::Right);
        let rows = missed.map(|(i, (t, _))| {
            let p = self.pair_of(t);
            let read = |i: usize| p.of[i].syl.iter().map(Syl::pinyin).collect::<Vec<_>>().join(" ");
            let words = [t.left, 1 - t.left];
            span()
                .class("row grow")
                .kid(self.speaker.small(&format!("Play {} and {}", read(words[0]), read(words[1])), Msg::Replay(i)))
                .kid(span().class("grow").kids(words.map(|i| screen::word_row(vx, &p.of[i].w, &p.of[i].en))))
        });
        end(&self.run, Msg::Start)
            .kid(div().class("wide").kid(h3("Right answers for each contrast")).kid(div().class("bars kinds").id("by-kind").kids(bars)))
            .review("Listen to these pairs again", rows.collect())
            .view()
    }
}

/// A note of the pack. Its Chinese words are marked as Chinese.
fn note(s: &str) -> Node<Msg> {
    let han = |c: char| ts_kit::lang::script::is_han(c);
    let parts: Vec<String> = s.chars().fold(Vec::new(), |mut v: Vec<String>, c| {
        match v.last_mut() {
            Some(x) if x.chars().next_back().is_some_and(han) == han(c) => x.push(c),
            _ => v.push(c.to_string()),
        }
        v
    });
    p("").class("pack-note").kids(parts.into_iter().map(|x| if x.starts_with(han) { span().zh().text(x) } else { text(x) }))
}

ts_kit::applet!(App);
