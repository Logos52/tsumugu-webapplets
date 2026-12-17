//! Tone-sandhi visualizer: the learner types a phrase, and the tones that change when it is
//! spoken move from the dictionary shape to the spoken one, with the rule beside them.

pub mod figure;

use figure::Piece;
use ts_kit::lang::sandhi::Rule;
use ts_kit::lang::script::{is_han, simplified_only};
use ts_kit::packs::{Sentence, SentencePack, strip, text};
use ts_kit::prelude::*;

/// Words of the dictionary that show one rule each.
pub const EXAMPLES: [&str; 5] = ["你好", "一樣", "一起", "不是", "不客氣"];
/// Longer phrases do not fit on a screen.
const MOST: usize = 30;
/// The dictionary shapes stand still for this long, then they move.
const HOLD_MS: f64 = 250.0;
const MOVE_MS: f64 = 450.0;

/// Why a phrase cannot be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Problem {
    NoChinese,
    Simplified,
    Unknown,
    Long,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    text: String,
    shown: bool,
    problem: Option<Problem>,
}

pub struct App {
    s: Saved,
    speaker: Speaker,
    pieces: Vec<Piece>,
    /// Meaning of the whole phrase, when it is a sentence of the pack.
    en: String,
    sentences: Vec<Sentence>,
    began: f64,
    /// How far the shapes have moved, 0 to 1.
    part: f32,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Text(String),
    Show,
    Example(&'static str),
    Sentence,
    Play,
    /// The same syllables without the changes.
    PlayPlain,
    Sound(Sound),
}

impl App {
    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }
    pub fn problem(&self) -> Option<Problem> {
        self.s.problem
    }
    fn changes(&self) -> impl Iterator<Item = (String, Rule, u8)> {
        self.pieces.iter().flat_map(|p| p.tones.iter().enumerate().filter_map(|(i, t)| Some((p.char(i), t.rule?, t.spoken))))
    }
    fn toks(&self) -> Vec<Tok> {
        self.pieces.iter().map(|p| p.tok.clone()).collect()
    }
    /// Reads the text of the field. A sentence of the pack brings its own words and meaning.
    fn read(&mut self, env: &Env) {
        self.pieces.clear();
        self.en.clear();
        let t = self.s.text.trim();
        let own = self.sentences.iter().find(|s| strip(&text(&s.t)) == strip(t));
        let toks = own.map_or_else(|| env.toks(t), |s| s.t.clone());
        self.s.problem = if !t.chars().any(is_han) {
            Some(Problem::NoChinese)
        } else if !simplified_only(t).is_empty() {
            Some(Problem::Simplified)
        } else if t.chars().filter(|c| is_han(*c)).count() > MOST {
            Some(Problem::Long)
        } else if env.spoken(&toks).is_empty() {
            Some(Problem::Unknown)
        } else {
            self.en = own.map(|s| s.en.clone()).unwrap_or_default();
            self.pieces = figure::pieces(env, &toks);
            None
        };
        self.s.shown = self.s.problem.is_none();
    }
    fn show(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        self.read(&env);
        self.speaker.reset();
        if self.s.problem.is_some() {
            cx.sfx(Sfx::Wrong);
            cx.fx(Fx::Shake { at: "phrase".into() });
            cx.hush();
            return;
        }
        let some = self.changes().next().is_some();
        cx.sfx(if some { Sfx::Whoosh } else { Sfx::Tap });
        self.began = cx.now;
        self.part = if cx.still || !some { 1.0 } else { 0.0 };
        self.play(cx);
    }
    fn play(&mut self, cx: &mut Cx<Msg>) {
        let clip = cx.env.clip(&self.toks());
        self.speaker.play(cx, Play::one(clip), Msg::Sound);
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 75,
        slug: "tone-sandhi-visualizer",
        title: "Tone-sandhi visualizer",
        how: "Type a phrase in Chinese characters and press Show, or choose an example. Each tone is drawn over its character. When a tone changes in speech, an arrow shows the old and the new tone, and the rule stands below.",
        packs: &["sentences"],
        states: &["idle", "typing", "shown", "error"],
        note: "Some phrases can be grouped in more than one way, and then speakers differ in the third tones they change. The applet shows one common way.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: SentencePack = cx.env.pack("sentences")?;
        let s: Saved = saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        let again = s.shown || s.problem.is_some();
        let sentences = pack.sentences;
        let mut app = App { s, speaker: Speaker::default(), pieces: vec![], en: String::new(), sentences, began: 0.0, part: 1.0 };
        if again {
            let env = cx.env.clone();
            app.read(&env);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Text(t) => {
                self.s = Saved { text: t, ..Saved::default() };
                if self.speaker.on {
                    self.speaker.stop(cx);
                }
            }
            Msg::Show => {
                self.show(cx);
                // This also closes the keyboard of a phone, which would cover the drawing.
                cx.focus(if self.s.shown { "speaker" } else { "phrase" });
            }
            Msg::Example(w) => {
                self.s.text = w.into();
                self.show(cx);
            }
            Msg::Sentence => {
                let env = cx.env.clone();
                let some = |s: &&Sentence| env.spoken(&s.t).iter().any(|t| t.rule.is_some()) && text(&s.t) != self.s.text;
                let list: Vec<&Sentence> = self.sentences.iter().filter(some).collect();
                if let Some(s) = cx.rng.pick(&list) {
                    self.s.text = text(&s.t);
                    self.show(cx);
                }
            }
            Msg::Play => self.play(cx),
            Msg::PlayPlain => {
                let syl = self.pieces.iter().flat_map(|p| &p.syl).map(|s| (s.base.clone(), s.tone)).collect();
                let clip = Clip { text: self.s.text.clone(), syl, url: None };
                // The device's voice changes the tones by itself, so only the computer voice
                // can say the phrase without the changes.
                self.speaker.play(cx, Play::one(clip).voice(Voice::Computer(0)), Msg::Sound);
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
        }
    }

    fn animating(&self) -> bool {
        self.s.shown && self.part < 1.0
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.part = ((cx.now - self.began - HOLD_MS) / MOVE_MS).clamp(0.0, 1.0) as f32;
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        let dock = if self.s.shown { self.dock(vx) } else { empty() };
        let body = match self.state() {
            "shown" => div()
                .class("scene tv-scene")
                .kid(figure::view(vx, &self.pieces, self.part))
                .kid(when(!self.en.is_empty(), || p(self.en.clone()).class("big")))
                .kid(self.unknown()),
            "error" => div().class("scene").kid(self.wrong()),
            _ => div().class("scene").kid(self.idle(vx)),
        };
        div().class("play").kid(self.ask(vx)).kid(body).kid(dock)
    }

    fn state(&self) -> &'static str {
        match (&self.s, self.s.text.trim().is_empty()) {
            (Saved { problem: Some(_), .. }, _) => "error",
            (Saved { shown: true, .. }, _) => "shown",
            (_, true) => "idle",
            _ => "typing",
        }
    }

    fn save(&self) -> Value {
        json!(self.s)
    }
}

impl App {
    /// The field and the examples. They stay in place in every state.
    fn ask(&self, vx: &Vx) -> Node<Msg> {
        let input = field("Phrase in Chinese characters", self.s.text.clone())
            .id("phrase")
            .attr("lang", "zh-Hant-TW")
            .class(if self.s.problem.is_some() { "wrong" } else { "" })
            .attr_if(self.s.problem.is_some(), "aria-invalid", "true")
            .on_input(Msg::Text);
        let examples = EXAMPLES.iter().map(|w| {
            let en = vx.env.lex.get(w).map(|e| e.en.clone()).unwrap_or_default();
            btn("")
                .class("quiet tv-example")
                .id(format!("ex-{w}"))
                .pressed(self.s.text == **w)
                .aria(format!("{w}, {en}"))
                .kid(span().zh().text(*w))
                .kid(small(en))
                .on_click(Msg::Example(w))
        });
        div()
            .class("tv-ask")
            .kid(
                div()
                    .class("field")
                    .kid(el("label").attr("for", "phrase").text("Phrase in Chinese characters"))
                    .kid(div().class("tv-field").kid(input).kid(btn("Show").class("go").id("show").hotkey("Enter").on_click(Msg::Show))),
            )
            .kid(
                div()
                    .class("tv-examples")
                    .role("group")
                    .aria("Examples")
                    .kids(examples)
                    .kid(btn("A sentence").class("quiet tv-example").id("sentence").on_click(Msg::Sentence)),
            )
    }

    fn idle(&self, vx: &Vx) -> Node<Msg> {
        if self.state() == "typing" {
            return p("Press Show to see the tones.").class("muted");
        }
        let syl = ts_kit::lang::syllable::parse_zhuyin("ㄧㄣ").unwrap_or_default();
        div()
            .class("start")
            .kid(div().class("mark-cell").kid(zh::cells("音", &syl, vx.ruby)).kid(span().class("muted").text("sound")))
            .kid(p("Type a phrase or choose an example. You see which tones change when it is spoken.").class("lead"))
    }

    fn wrong(&self) -> Node<Msg> {
        let zh = |s: &'static str| span().zh().text(s);
        let (head, what) = match self.s.problem {
            Some(Problem::Simplified) => {
                ("These are Simplified characters", p("Type the phrase in Traditional characters, as it is written in Taiwan."))
            }
            Some(Problem::Long) => ("This is too long", p(format!("Type a phrase of up to {MOST} characters."))),
            Some(Problem::Unknown) => (
                "The dictionary has no reading for this",
                p("Without the reading the tones are not known. Try a phrase with more common words."),
            ),
            _ => ("There are no Chinese characters here", p("Type a phrase in characters, for example ").kid(zh("你好")).text(", hello.")),
        };
        div().class("stack").role("alert").kid(h2(head).class("badc")).kid(what)
    }

    /// Characters without a reading.
    fn unknown(&self) -> Node<Msg> {
        let none: String =
            self.pieces.iter().filter(|p| p.syl.is_empty() && p.tok.w.chars().any(is_han)).map(|p| p.tok.w.as_str()).collect();
        when(!none.is_empty(), || {
            p("The dictionary has no reading for ").class("warnc").kid(span().zh().text(none)).text(". No tone is drawn there.")
        })
    }

    fn dock(&self, _vx: &Vx) -> Node<Msg> {
        // Each rule once, with the characters it changed.
        let mut rules: Vec<(Rule, u8, String)> = Vec::new();
        for (c, rule, to) in self.changes() {
            match rules.iter_mut().find(|r| r.0 == rule && r.1 == to) {
                Some(r) if !r.2.contains(&c) => r.2.push_str(&c),
                Some(_) => {}
                None => rules.push((rule, to, c)),
            }
        }
        let lines = rules.iter().map(|(rule, to, who)| {
            let line = figure::rule_line(*rule, *to);
            let who = (*rule == Rule::ThirdThird).then(|| span().class("tv-who zh").attr("lang", "zh-Hant-TW").text(who.clone()));
            div().class("tv-rule").kids(who).kid(line)
        });
        let say = div().class("say").role("status").kids(lines);
        let say = if rules.is_empty() { say.kid(p("No tone changes in this phrase.")) } else { say };
        div()
            .class("dock info")
            .kid(say.kid(self.speaker.voice()))
            .kid(when(!rules.is_empty(), || btn("Play the dictionary tones").class("btn").id("plain").on_click(Msg::PlayPlain)))
            .kid(btn("Play as spoken").class("go").id("speaker").hotkey(" ").on_click(Msg::Play))
    }
}

ts_kit::applet!(App);
