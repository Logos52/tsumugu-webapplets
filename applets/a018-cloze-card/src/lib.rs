//! Cloze card: a sentence with one word missing. The learner picks the word or types it.

pub mod items;

pub use items::{Cover, Item};
use items::{candidates, full_word, possible, suggest};
use ts_kit::packs::{Sentence, SentencePack};
use ts_kit::prelude::*;
use ts_kit::typed::Look;

const ROUND: usize = 10;
/// How long the word lies in the blank before it is judged.
pub const LANDING: f64 = 260.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    #[default]
    Pick,
    Type,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    how: How,
    cover: Cover,
    run: Run,
    item: Item,
    text: String,
    keys: bool,
}

pub struct App {
    pub how: How,
    pub cover: Cover,
    pub run: Run,
    pub item: Item,
    pub typed: Typed,
    /// Words with the sound that was typed.
    pub found: Vec<String>,
    pub sentences: Vec<Sentence>,
    speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Msg {
    How(How),
    Cover(Cover),
    Start,
    Pick(usize),
    Typed(TypedMsg),
    /// Takes one of the words with the typed sound.
    Take(usize),
    Hint,
    Check,
    Landed,
    Play,
    Sound(Sound),
    Next,
}

impl App {
    /// The sentence on the screen and the word that is missing from it.
    pub fn here(&self) -> Option<(&Sentence, &Tok)> {
        let s = self.sentences.iter().find(|s| s.id == self.item.sentence)?;
        Some((s, s.t.get(self.item.at)?))
    }
    /// What belongs in the blank: the word, or one character of it.
    pub fn answer(&self) -> String {
        self.here().map(|(_, t)| self.item.part(&t.w)).unwrap_or_default()
    }
    fn is_right(&self, env: &Env, given: &str) -> bool {
        let Some((s, t)) = self.here() else { return false };
        let given = ts_kit::packs::strip(given);
        match self.item.gap {
            None => given == t.w || items::also_right(env, s, self.item.at).contains(&given),
            // Typing the whole word answers the question as well.
            Some(_) => given == self.item.part(&t.w) || given == t.w,
        }
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        self.item = Item::read(self.run.id()).unwrap_or_default();
        self.typed.clear();
        self.found.clear();
        self.speaker.reset();
        let Some((s, _)) = self.here() else { return };
        if self.how == How::Pick {
            self.item.options = items::options(&mut cx.rng, &env, s, self.item.at, self.item.gap);
        } else if !self.typed.keys {
            cx.focus("answer");
        }
    }
    fn look_up(&mut self, env: &Env) {
        self.found = suggest(env, self.unfinished());
    }
    /// The zhuyin or pinyin at the end of the typed text that is not a character yet.
    fn unfinished(&self) -> &str {
        let t = &self.typed.text;
        let from = t.char_indices().rev().find(|(_, c)| ts_kit::lang::script::is_han(*c)).map_or(0, |(i, c)| i + c.len_utf8());
        t[from..].trim_matches(|c: char| c.is_whitespace() || ts_kit::packs::PUNCT.contains(c))
    }
    pub fn can_check(&self) -> bool {
        !self.typed.is_empty() && self.unfinished().is_empty()
    }
    fn give(&mut self, w: String, cx: &mut Cx<Msg>) {
        self.item.given = Some(w);
        cx.sfx(Sfx::Drop);
        cx.after(LANDING, Msg::Landed);
    }
    fn judge(&mut self, cx: &mut Cx<Msg>) {
        let Some(given) = self.item.given.clone().filter(|_| self.run.stage == Stage::Ask) else { return };
        let env = cx.env.clone();
        let right = self.is_right(&env, &given);
        let mark = match (right, self.item.hint) {
            (true, false) => Mark::Right,
            (true, true) => Mark::Half,
            _ => Mark::Wrong,
        };
        let ms = self.run.judge(cx, mark, "blank");
        let Some((s, t)) = self.here() else { return };
        let answer = self.answer();
        let mut r = Scored::new(self.run.id()).right(right).ms((ms - LANDING).max(0.0)).hints(u32::from(self.item.hint)).word(&t.w);
        r = r.skill(if self.how == How::Pick { Skill::Recognise } else { Skill::Recall });
        r = r.with("sentence", s.id.as_str()).with("mode", json!(self.how)).with("expected", answer.as_str());
        if self.item.gap.is_some() {
            r = r.with("character", answer.as_str());
        }
        if !right {
            let form = items::same_sound(&env, &answer, &given) || !ts_kit::lang::script::simplified_only(&given).is_empty();
            r = r.error(if form { ErrorType::Form } else { ErrorType::Meaning }).with("chosen", given.as_str());
        }
        cx.result(r);
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 18,
        slug: "cloze-card",
        title: "Cloze card",
        how: "Read the sentence and its English meaning, and find what is missing. Pick it, or type it in characters. When you type zhuyin or pinyin, choose the characters from the list.",
        packs: &["sentences"],
        states: &["idle", "prompt", "answered", "feedback", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let env = cx.env.clone();
        let sentences = env.pack::<SentencePack>("sentences")?.sentences;
        if possible(&env, &sentences, Cover::Word).is_empty() {
            return Err(Fault::pack("sentences", "it has no sentence with a word to leave out"));
        }
        let mut app = App {
            how: env.option("answer", How::default()),
            cover: env.option("blank", Cover::default()),
            run: Run::default(),
            item: Item::default(),
            typed: Typed::default(),
            found: vec![],
            sentences,
            speaker: Speaker::default(),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            (app.how, app.cover) = (s.how, s.cover);
            let fits = |id: &String| Item::read(id).is_some_and(|i| i.exists(&app.sentences));
            if s.run.ids.iter().all(fits) && (s.item == Item::default() || s.item.exists(&app.sentences)) {
                (app.run, app.item) = (s.run, s.item);
                app.typed.update(TypedMsg::Text(s.text));
                app.typed.keys = s.keys;
                app.look_up(&env);
                app.run.resume(cx.now);
                if app.run.stage == Stage::Ask && app.item.given.is_some() {
                    cx.after(LANDING, Msg::Landed);
                }
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        let open = self.run.stage == Stage::Ask && self.item.given.is_none();
        match msg {
            Msg::How(h) => self.how = h,
            Msg::Cover(c) => self.cover = c,
            Msg::Start => {
                let ids = candidates(cx, &self.sentences, self.cover, ROUND);
                self.run = Run::start(ids, cx.now);
                self.ask(cx);
            }
            Msg::Pick(i) if open => {
                if let Some(w) = self.item.options.get(i).cloned() {
                    self.give(w, cx);
                }
            }
            Msg::Typed(m) if open => {
                if !matches!(m, TypedMsg::Text(_)) {
                    cx.sfx(Sfx::Tap);
                }
                self.typed.update(m);
                self.look_up(&cx.env.clone());
            }
            Msg::Take(i) if open => {
                let Some(w) = self.found.get(i).cloned() else { return };
                let keep = self.typed.text.trim_end().len() - self.unfinished().len();
                let text = format!("{}{w}", &self.typed.text[..keep]);
                self.typed.update(TypedMsg::Text(text));
                self.found.clear();
                cx.sfx(Sfx::Drop);
                cx.focus(if self.typed.keys { "check" } else { "answer" });
            }
            Msg::Hint if open => {
                self.item.hint = true;
                cx.sfx(Sfx::Pick);
            }
            Msg::Check if open && self.can_check() => self.give(ts_kit::packs::strip(&self.typed.text), cx),
            Msg::Landed => self.judge(cx),
            Msg::Play => {
                let Some((s, _)) = self.here() else { return };
                let clip = cx.env.clip(&s.t);
                self.speaker.play(cx, Play::one(clip), Msg::Sound);
            }
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next => {
                self.speaker.stop(cx);
                if self.run.next(cx, json!({ "mode": self.how, "blank": self.cover })) {
                    self.item = Item::default();
                    self.typed.clear();
                } else {
                    self.ask(cx);
                }
            }
            _ => {}
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => self.first(vx),
            Stage::Done => self.last(vx),
            _ => self.card(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask if self.item.given.is_some() => "answered",
            Stage::Ask => "prompt",
            Stage::Told => "feedback",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            how: self.how,
            cover: self.cover,
            run: self.run.clone(),
            item: self.item.clone(),
            text: self.typed.text.clone(),
            keys: self.typed.keys,
        })
    }
}

/// Name of an option for dragging it into the blank.
fn payload(i: usize) -> String {
    format!("w{i}")
}

impl App {
    fn first(&self, vx: &Vx) -> Node<Msg> {
        start("A word is missing from each sentence. The English sentence tells you what it has to say.", Msg::Start)
            .mark(vx, "空", "ㄎㄨㄥˋ", "blank")
            .kid(choice(
                "How you answer",
                vec![
                    ("Pick from four".into(), self.how == How::Pick, Msg::How(How::Pick)),
                    ("Type it".into(), self.how == How::Type, Msg::How(How::Type)),
                ],
            ))
            .kid(choice(
                "What is missing",
                vec![
                    ("A whole word".into(), self.cover == Cover::Word, Msg::Cover(Cover::Word)),
                    ("One character".into(), self.cover == Cover::Character, Msg::Cover(Cover::Character)),
                ],
            ))
            .view()
    }

    fn last(&self, vx: &Vx) -> Node<Msg> {
        let rows = self.run.missed().into_iter().filter_map(|id| {
            let i = Item::read(id)?;
            let s = self.sentences.iter().find(|s| s.id == i.sentence)?;
            let mark = move |k: usize| if k == i.at { "mark" } else { "" };
            Some(div().class("again").kid(zh::line(&s.t).mark(&mark).view(vx).class("small")).kid(p(s.en.clone()).class("muted")))
        });
        end(&self.run, Msg::Start).review("Read these again", rows.collect()).view()
    }

    fn card(&self, vx: &Vx) -> Node<Msg> {
        let Some((s, t)) = self.here() else { return empty() };
        let told = self.run.stage == Stage::Told;
        let what = if self.item.gap.is_some() { "character" } else { "word" };
        let ask = match self.how {
            How::Pick => format!("Which {what} is missing?"),
            How::Type => format!("Type the missing {what}"),
        };
        let words = s.t.iter().filter(|t| !t.is_punct()).count();
        let sentence = div()
            .class("cloze")
            .class_if(words > 9, "long")
            .kid(zh::line(&s.t[..self.item.at]).view(vx))
            .kid(self.blank(vx, s, t, told))
            .kid(zh::line(&s.t[self.item.at + 1 + self.marks_after(s)..]).view(vx));
        let body = div()
            .class("scene top")
            .kid(h2(ask).class("ask"))
            .kid(sentence)
            .kid(
                div()
                    .class("row mid under")
                    .kid(p(s.en.clone()).class("means"))
                    .kid(when(told, || self.speaker.small("Play the sentence", Msg::Play).id("play").hotkey("p"))),
            )
            .kid(match self.how {
                How::Pick => self.options(vx, told),
                How::Type => self.field(vx, told),
            });
        // The word slides from its option into the blank.
        div().class("play").attr("data-fly", "").kid(self.run.strip()).kid(body).kid(self.dock(vx, t, told))
    }

    /// Punctuation right after the blank. It stays on the same line as the blank.
    fn marks_after(&self, s: &Sentence) -> usize {
        s.t[self.item.at + 1..].iter().take_while(|t| t.is_punct()).count()
    }

    /// The missing word as cells of an exercise book, one for each character.
    fn blank(&self, vx: &Vx, s: &Sentence, t: &Tok, told: bool) -> Node<Msg> {
        let typed: Vec<char> = ts_kit::packs::strip(&self.typed.text).chars().filter(|c| ts_kit::lang::script::is_han(*c)).collect();
        let given = self.item.given.as_deref();
        // After the answer the right word stands here, or the learner's when it fits as well.
        let w = if told { given.filter(|g| self.is_right(vx.env, g) && self.item.gap.is_none()).unwrap_or(&t.w) } else { &t.w };
        let inside: Vec<char> = match given {
            Some(g) if !told => g.chars().collect(),
            _ => typed,
        };
        let syl = vx.env.lex.syllables(&Tok { w: w.to_string(), ..if w == t.w { t.clone() } else { Tok::default() } });
        let fits = syl.len() == w.chars().count();
        let mut left = inside.into_iter();
        let cells = w.chars().enumerate().map(|(i, c)| {
            let gap = self.item.gap.is_none_or(|g| g == i);
            let shown = if told || !gap { Some(c) } else { left.next() };
            let cell = span().class("cell").class_if(gap && !told, "open").kid(match shown {
                Some(c) => span().class("h").text(c.to_string()),
                None => empty(),
            });
            let read = told || !gap || self.item.hint;
            let ruby = if self.item.hint && gap { vx.ruby.always() } else { vx.ruby_for(w) };
            match (syl.get(i), ruby) {
                (Some(s), Ruby::Zhuyin) if read && fits => span().class("cellbox zy").kid(cell).kid(span().class("col").kid(zh::zhuyin(s))),
                (Some(s), Ruby::Pinyin) if read && fits => {
                    span().class("cellbox pin").kid(span().class("r").hidden_from_readers().text(s.pinyin())).kid(cell)
                }
                _ => span().class("cellbox").kid(cell),
            }
        });
        let mut word = span().class("cells").kids(cells).zh();
        if told {
            word = word.class("hit");
        } else if let Some(i) = given.and_then(|g| self.item.options.iter().position(|o| o == g)) {
            // It carries the option's name, so the runtime knows where it came from. It is
            // switched off, so it cannot be dragged away again.
            word = word.attr("data-drag", payload(i)).disabled(true);
        }
        let n = self.item.part(&t.w).chars().count();
        let said = if n == 1 { "blank, 1 character".to_string() } else { format!("blank, {n} characters") };
        let mut hole = span().class("blank").id("blank").kid(when(!told, || span().class("sr").text(said))).kid(word);
        if self.how == How::Pick && given.is_none() {
            let of = self.item.options.len();
            hole = hole.class("zone").zone("blank", move |e| (0..of).find(|i| payload(*i) == e.payload).map(Msg::Pick));
        }
        let after = s.t[self.item.at + 1..].iter().take_while(|t| t.is_punct()).map(|t| span().class("pu").text(t.w.clone()));
        span().class("g").kid(hole).kid(span().class("line").zh().kids(after))
    }

    fn options(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let of = &self.item.options;
        let chosen = self.item.given.as_ref().and_then(|g| of.iter().position(|o| o == g));
        let mut list = options("Words for the blank", Msg::Pick).chosen(chosen).off(chosen.is_some());
        for o in of {
            let t = Tok::new(o);
            let en = vx.env.gloss(&t);
            list = if told {
                let word = zh::chars(o, &vx.env.lex.syllables(&t), vx.ruby).zh();
                let name = if en.is_empty() { o.clone() } else { format!("{o}, {en}") };
                list.add(name, span().class("col").kid(word).kid(when(!en.is_empty(), || small("").kids(mixed(&en)))))
            } else {
                list.word(o, &[], Ruby::None)
            };
        }
        if told {
            let a = self.answer();
            list = list.reveal(&of.iter().position(|o| *o == a).into_iter().collect::<Vec<_>>());
        }
        match list.view() {
            // Options can also be dragged into the blank.
            Node::El(mut e) if chosen.is_none() => {
                e.kids = e.kids.into_iter().enumerate().map(|(i, k)| k.drag(payload(i))).collect();
                Node::El(e)
            }
            n => n,
        }
    }

    fn field(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let off = self.item.given.is_some();
        if told {
            return empty();
        }
        let rest = self.unfinished();
        let note = if rest.is_empty() {
            "Characters, zhuyin or pinyin."
        } else if self.found.is_empty() && suggestable(rest) {
            "No word here has this sound."
        } else {
            ""
        };
        let found =
            div().class("found").role("group").aria("Characters with this sound").kids(self.found.iter().enumerate().map(|(i, w)| {
                btn(w.clone()).zh().class("quiet").id(format!("found-{i}")).attr_if(i == 0, "data-hotkey", "Enter").on_click(Msg::Take(i))
            }));
        let look = Look::new(if self.item.gap.is_some() { "Missing character" } else { "Missing word" }).zh().keys().off(off);
        div().class("col wide typing").kid(if self.found.is_empty() { p(note).class("found muted") } else { found }).kid(self.typed.view(
            vx,
            look,
            Msg::Typed,
        ))
    }

    fn dock(&self, vx: &Vx, t: &Tok, told: bool) -> Node<Msg> {
        if !told {
            if self.how == How::Pick || self.item.given.is_some() {
                return dock(if self.item.given.is_some() { "" } else { "Press the word, or drag it into the blank." }, vec![]);
            }
            let hint = btn("Show the sound").class("btn").id("hint").disabled(self.item.hint).on_click(Msg::Hint);
            let check = btn("Check").class("go").id("check").hotkey("Enter").disabled(!self.can_check()).on_click(Msg::Check);
            return dock("", vec![hint, check]);
        }
        let given = self.item.given.clone().unwrap_or_default();
        let right = self.is_right(vx.env, &given);
        let gloss = vx.env.gloss(t);
        let mut v = verdict(right, if right { "Right" } else { "Not this one" });
        // After picking a whole word, its meaning already stands on the option.
        let seen = right && self.how == How::Pick && self.item.gap.is_none();
        v = v.kid(when(!seen, || screen::word_row(vx, &t.w, &gloss)));
        if right && self.item.gap.is_none() && given != t.w {
            v = v.kid(zh_note(&given, " fits here as well."));
        }
        if !right && (self.how == How::Type || items::same_sound(vx.env, &self.answer(), &given)) {
            v = v.kid(self.reason(vx, &given));
        }
        v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }

    /// What was wrong with the answer.
    fn reason(&self, vx: &Vx, given: &str) -> Node<Msg> {
        let answer = self.answer();
        let simplified = ts_kit::lang::script::simplified_only(given);
        if !simplified.is_empty() {
            return zh_note(given, " is written with Simplified characters. Taiwan uses Traditional characters.");
        }
        let diff = || when(self.how == How::Type, || p("You typed ").kid(diff::chars(&answer, given)));
        if items::same_sound(vx.env, &answer, given) {
            return div().kid(diff()).kid(p("The sound is right. The character is a different one."));
        }
        let whole = full_word(given, self.item.gap, self.here().map_or("", |(_, t)| &t.w));
        let en = vx.env.gloss(&Tok::new(&whole));
        if en.is_empty() { diff() } else { zh_note(&whole, " means “").kids(mixed(&en)).kid(text("”.")) }
    }
}

/// An English sentence that begins with a Chinese word.
fn zh_note(w: &str, rest: impl Into<Str>) -> Node<Msg> {
    p("").kid(span().zh().class("said").text(w.to_string())).kid(text(rest))
}

/// English with the Chinese in it marked as Chinese.
fn mixed(s: &str) -> Vec<Node<Msg>> {
    let han = |c: char| ts_kit::lang::script::is_han(c);
    let mut out: Vec<(bool, String)> = Vec::new();
    for c in s.chars() {
        match out.last_mut() {
            Some((zh, run)) if *zh == han(c) => run.push(c),
            _ => out.push((han(c), c.to_string())),
        }
    }
    out.into_iter().map(|(zh, run)| if zh { span().zh().text(run) } else { text(run) }).collect()
}

/// True when the text is a whole reading, so that it could have matched a word.
fn suggestable(rest: &str) -> bool {
    ts_kit::lang::syllable::parse_any(rest).is_some()
}

ts_kit::applet!(App);
