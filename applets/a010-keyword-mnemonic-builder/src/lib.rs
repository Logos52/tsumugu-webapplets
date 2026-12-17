//! Keyword mnemonic builder: find an English word that sounds like a Chinese word, write a
//! picture or story that joins it to the meaning, and save both on the word's card.

pub mod alike;

use alike::alike;
use ts_kit::packs::{CharInfo, ComponentPack};
use ts_kit::prelude::*;

/// Words shown at once when the learner picks one.
const PAGE: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    #[default]
    Idle,
    /// Picking a word.
    Choose,
    Edit,
    Saved,
}

/// What the learner has written for a word and not saved yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub keyword: String,
    pub story: String,
}

/// Why nothing was saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    Both,
    Story,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    step: Step,
    word: String,
    drafts: BTreeMap<String, Draft>,
}

pub struct App {
    pub step: Step,
    /// The word on the screen, in characters.
    pub word: String,
    pub drafts: BTreeMap<String, Draft>,
    pub missing: Option<Missing>,
    find: String,
    pages: usize,
    /// "Remove" was pressed once.
    sure: bool,
    speaker: Speaker,
    opened: f64,
    /// The learner's words in the order they are offered.
    offer: Vec<usize>,
    chars: BTreeMap<String, CharInfo>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Choose,
    Find(String),
    More,
    Open(String),
    Play,
    Sound(Sound),
    /// A suggested keyword was pressed.
    Suggest(&'static str),
    Keyword(String),
    Story(String),
    Save,
    Remove,
}

/// Words that went wrong in any applet come first, then words the learner is learning, then
/// the others from easy to hard, then the known ones.
fn offer(env: &Env, store: &Store) -> Vec<usize> {
    let mut wrong: BTreeMap<String, i32> = BTreeMap::new();
    for r in store.log().iter() {
        if let (Some(false), Some(w)) = (r.correct, r.note("word")) {
            *wrong.entry(w.to_string()).or_default() += 1;
        }
    }
    let notes = store.words();
    let mut all: Vec<usize> = (0..env.words.len()).collect();
    all.sort_by_key(|i| {
        let w = &env.words[*i];
        let status = match notes.get(&w.w).and_then(|n| n.status) {
            Some(Status::Learning) => 0,
            None | Some(Status::New) => 1,
            Some(Status::Known) => 2,
        };
        (-wrong.get(&w.w).copied().unwrap_or(0), status, w.level)
    });
    all
}

fn has_aid(n: &WordNote) -> bool {
    n.keyword.is_some() || n.mnemonic.is_some()
}

fn draft_of(n: &WordNote) -> Draft {
    Draft { keyword: n.keyword.clone().unwrap_or_default(), story: n.mnemonic.clone().unwrap_or_default() }
}

/// Each syllable of a word once, with the first character that has it.
fn sounds(w: &Word) -> Vec<(String, Syl)> {
    let han: Vec<char> = w.w.chars().filter(|c| ts_kit::lang::script::is_han(*c)).collect();
    let mut out: Vec<(String, Syl)> = Vec::new();
    for (i, s) in w.syl.iter().enumerate() {
        if out.iter().all(|(_, o)| o.base != s.base) {
            let c = if han.len() == w.syl.len() { han[i].to_string() } else { String::new() };
            out.push((c, s.clone()));
        }
    }
    out
}

impl App {
    pub fn draft(&self) -> Draft {
        self.drafts.get(&self.word).cloned().unwrap_or_default()
    }
    fn change(&mut self, f: impl FnOnce(&mut Draft)) {
        f(self.drafts.entry(self.word.clone()).or_default());
        self.missing = None;
        self.sure = false;
    }
    /// Leaves the word on the screen. What was written and not saved stays for the next time
    /// the word is opened.
    fn leave(&mut self, store: &Store) {
        let same = self.drafts.get(&self.word).is_some_and(|d| *d == draft_of(&store.word(&self.word)));
        if same {
            self.drafts.remove(&self.word);
        }
        self.missing = None;
        self.sure = false;
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        if let Some(w) = env.word(&self.word) {
            self.speaker.play(cx, Play::one(env.clip_word(w)), Msg::Sound);
        }
    }
    fn save_aid(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let Some(w) = env.word(&self.word) else { return };
        let d = self.draft();
        let (k, s) = (d.keyword.trim().to_string(), d.story.trim().to_string());
        if s.is_empty() {
            self.missing = Some(if k.is_empty() { Missing::Both } else { Missing::Story });
            cx.sfx(Sfx::Tap);
            cx.fx(Fx::Shake { at: if k.is_empty() { "keyword".into() } else { "story".into() } });
            cx.focus(if k.is_empty() { "keyword" } else { "story" });
            return;
        }
        cx.store.set_word(&w.w, |n| {
            n.keyword = (!k.is_empty()).then(|| k.clone());
            n.mnemonic = Some(s.clone());
        });
        self.drafts.remove(&self.word);
        let ms = (cx.now - self.opened).max(0.0);
        // Nothing was right or wrong here, and writing a memory aid shows no skill yet.
        cx.result(Scored::new(&w.id).word(&w.w).ms(ms).with("mode", "mnemonic").with("keyword", k).with("story", s));
        let all = cx.store.words().values().filter(|n| has_aid(n)).count();
        cx.complete(json!({ "item": w.id, "saved": all }));
        self.step = Step::Saved;
        self.missing = None;
        cx.hush();
        self.speaker.on = false;
        cx.sfx(Sfx::Right);
        cx.buzz(12);
        cx.fx(Fx::Stamp { at: "aid".into(), text: "想" });
        cx.focus("next");
    }
    /// Words that fit what was typed, or the words on offer that have no memory aid yet.
    fn found<'a>(&self, vx: &'a Vx) -> Vec<&'a Word> {
        let q = self.find.trim().to_lowercase();
        let all = self.offer.iter().filter_map(|i| vx.env.words.get(*i));
        if q.is_empty() {
            return all.filter(|w| !vx.notes.get(&w.w).is_some_and(has_aid)).collect();
        }
        let plain: String = q.chars().filter(|c| !c.is_whitespace()).collect();
        let by_sound = |w: &Word| {
            let bases: String = w.syl.iter().map(|s| s.base.as_str()).collect();
            let marked: String = w.syl.iter().map(Syl::pinyin).collect();
            let zy: String = w.syl.iter().map(Syl::zhuyin).collect();
            bases.starts_with(&plain) || marked.starts_with(&plain) || zy.starts_with(&plain)
        };
        all.filter(|w| w.w.contains(&plain) || w.en.to_lowercase().contains(&q) || by_sound(w)).collect()
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 10,
        slug: "keyword-mnemonic-builder",
        title: "Keyword mnemonic builder",
        how: "Pick a word. Find an English word that sounds like it, then write a picture or a short story that has both the English word and the meaning in it. It is saved on the word's dictionary card, which every applet shows.",
        packs: &["components"],
        states: &["idle", "editing", "saved", "error"],
        note: "The English words are only similar in sound. Play the Chinese word to hear how it is really said.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let pack: ComponentPack = cx.env.pack("components")?;
        let kept = saved.and_then(|v| serde_json::from_value::<Kept>(v).ok()).unwrap_or_default();
        let mut app = App {
            step: kept.step,
            word: kept.word,
            drafts: kept.drafts,
            missing: None,
            find: String::new(),
            pages: 1,
            sure: false,
            speaker: Speaker::default(),
            opened: cx.now,
            offer: offer(&cx.env, &cx.store),
            chars: pack.chars.into_iter().map(|c| (c.c.clone(), c)).collect(),
        };
        app.drafts.retain(|w, _| cx.env.word(w).is_some());
        let known = cx.env.word(&app.word).is_some();
        let usable = match app.step {
            Step::Idle | Step::Choose => true,
            Step::Edit => known,
            Step::Saved => known && has_aid(&cx.store.word(&app.word)),
        };
        if !usable {
            app.step = Step::Idle;
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Choose => {
                self.leave(&cx.store);
                self.step = Step::Choose;
                self.find.clear();
                self.pages = 1;
                self.offer = offer(&cx.env, &cx.store);
                cx.hush();
                self.speaker.on = false;
                // Not the field: the keyboard of a phone would cover the words.
                cx.focus("which");
            }
            Msg::Find(s) => {
                self.find = s;
                self.pages = 1;
            }
            Msg::More => self.pages += 1,
            Msg::Open(w) => {
                self.leave(&cx.store);
                let note = cx.store.word(&w);
                self.drafts.entry(w.clone()).or_insert_with(|| draft_of(&note));
                self.word = w;
                self.step = Step::Edit;
                self.opened = cx.now;
                self.speaker.reset();
                self.say(cx);
                // Not the field: that would open the keyboard of a phone over the word.
                cx.focus("head");
            }
            Msg::Play => self.say(cx),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Suggest(word) => {
                // A second press takes the word out again.
                self.change(|d| {
                    let mut of: Vec<&str> = d.keyword.split_whitespace().collect();
                    match of.iter().position(|x| *x == word) {
                        Some(i) => {
                            of.remove(i);
                        }
                        None => of.push(word),
                    }
                    d.keyword = of.join(" ");
                });
                cx.sfx(Sfx::Pick);
                cx.fx(Fx::Pop { at: "keyword".into() });
            }
            Msg::Keyword(s) => self.change(|d| d.keyword = s),
            Msg::Story(s) => self.change(|d| d.story = s),
            Msg::Save if self.step == Step::Edit => self.save_aid(cx),
            Msg::Save => {}
            Msg::Remove if self.sure => {
                cx.store.set_word(&self.word, |n| (n.keyword, n.mnemonic) = (None, None));
                cx.tell();
                cx.announce("Removed.");
                self.drafts.remove(&self.word);
                self.sure = false;
                self.step = Step::Idle;
            }
            Msg::Remove => {
                self.sure = true;
                cx.announce("Press again to remove the memory aid.");
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.step {
            Step::Idle => start(
                "Pick a word, find an English word that sounds like it, and write a picture that joins the sound to the meaning.",
                Msg::Choose,
            )
            .mark(vx, "想", "ㄒㄧㄤˇ", "think")
            .label("Pick a word")
            .kid(self.list(vx))
            .view(),
            Step::Choose => self.choose(vx),
            Step::Edit => self.edit(vx),
            Step::Saved => self.saved(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.step {
            Step::Idle | Step::Choose => "idle",
            Step::Edit if self.missing.is_some() => "error",
            Step::Edit => "editing",
            Step::Saved => "saved",
        }
    }

    fn save(&self) -> Value {
        json!(Kept { step: self.step, word: self.word.clone(), drafts: self.drafts.clone() })
    }

    fn store_changed(&mut self, cx: &mut Cx<Msg>) {
        if self.step == Step::Saved && !has_aid(&cx.store.word(&self.word)) {
            self.step = Step::Idle;
        }
    }
}

impl App {
    /// Everything that has been saved, the word on the screen left out.
    fn list(&self, vx: &Vx) -> Node<Msg> {
        let skip = if self.step == Step::Saved { self.word.as_str() } else { "" };
        let rows: Vec<Node<Msg>> = vx
            .notes
            .iter()
            .filter(|(w, n)| has_aid(n) && w.as_str() != skip)
            .enumerate()
            .map(|(i, (w, n))| {
                let tok = Tok::new(w.as_str());
                let en = vx.env.word(w).map_or_else(|| vx.env.gloss(&tok), |x| x.en.clone());
                let edit = when(vx.env.word(w).is_some(), || {
                    btn("Edit").class("quiet").id(format!("edit-{i}")).aria(format!("Edit {w}")).on_click(Msg::Open(w.clone()))
                });
                let aid = div()
                    .class("grow")
                    .kid(p(en).class("muted"))
                    .kid(n.keyword.as_ref().map_or_else(empty, |k| p(k.clone()).class("keyword")))
                    .kid(n.mnemonic.as_ref().map_or_else(empty, |m| p(m.clone()).class("story")));
                li().key(w.clone()).kid(zh::line(&[tok]).view(vx).class("small")).kid(aid).kid(edit)
            })
            .collect();
        when(!rows.is_empty(), || {
            let title = if skip.is_empty() { "Your memory aids" } else { "Your other memory aids" };
            div().class("wide aids").kid(h3(title)).kid(ul().class("list").kids(rows))
        })
    }

    fn choose(&self, vx: &Vx) -> Node<Msg> {
        let all = self.found(vx);
        let shown = (self.pages * PAGE).min(all.len());
        let typed = !self.find.trim().is_empty();
        let tiles = all.iter().take(shown).enumerate().map(|(i, w)| {
            let done = vx.notes.get(&w.w).is_some_and(has_aid);
            let name = format!("{}, {}{}", w.w, w.en, if done { ", saved" } else { "" });
            button()
                .class("opt")
                .id(format!("word-{i}"))
                .key(w.id.clone())
                .aria(name)
                .attr_if(typed && i == 0, "data-hotkey", "Enter")
                .kid(zh::pair(vx, &[Tok::new(&w.w)], &w.en))
                .kid(when(done, || span().class("tag").text("saved")))
                .on_click(Msg::Open(w.w.clone()))
        });
        let note = match (typed, all.is_empty()) {
            (true, true) => "No word in your list fits. Try another spelling.",
            (false, true) => "Every word in your list has a memory aid.",
            (true, false) => "Enter opens the first word.",
            (false, false) => "Words that went wrong before come first.",
        };
        let body = div()
            .class("scene top")
            .kid(h2("Which word do you want to remember?").class("ask").id("which").attr("tabindex", "-1"))
            .kid(div().class("wide field").kid(el("label").attr("for", "find").text("Find a word")).kid(
                field("Find a word", self.find.clone()).id("find").attr("placeholder", "English, pinyin or characters").on_input(Msg::Find),
            ))
            .kid(div().class("opts words").role("group").aria("Words").attr("data-roving", "").kids(tiles))
            .kid(when(shown < all.len(), || btn("Show more words").class("quiet").id("more").on_click(Msg::More)));
        div().class("play two").kid(body).kid(dock(note, vec![]))
    }

    /// What the characters of the word are made of, or else what each one means.
    fn parts(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let mut seen: Vec<char> = Vec::new();
        let mut rows: Vec<Node<Msg>> = Vec::new();
        let many = w.w.chars().count() > 1;
        for c in w.w.chars() {
            if seen.contains(&c) {
                continue;
            }
            seen.push(c);
            let c = c.to_string();
            let name = |en: &str| div().class("row char").kid(span().zh().text(c.clone())).kid(noted(en));
            match self.chars.get(&c) {
                Some(info) => {
                    let parts = info.parts.iter().map(|x| li().kid(span().zh().class("part").text(x.c.clone())).kid(noted(&x.note)));
                    rows.push(div().class("made").kid(name(&info.en)).kid(ul().kids(parts)));
                }
                None if many => {
                    if let Some(e) = vx.env.lex.get(&c) {
                        rows.push(div().class("made").kid(name(&e.en)));
                    }
                }
                None => {}
            }
        }
        when(!rows.is_empty(), || div().class("wide block").kid(h3("The characters and their parts")).kids(rows))
    }

    fn edit(&self, vx: &Vx) -> Node<Msg> {
        let Some(w) = vx.env.word(&self.word) else { return empty() };
        let d = self.draft();
        let word = div().class("row head-word").kid(zh::cells(&w.w, &w.syl, vx.ruby.always())).kid(
            div().class("col").kid(h2(w.en.clone()).id("head").attr("tabindex", "-1")).kid(
                div().class("row").kid(self.speaker.small("Play the word", Msg::Play).id("speaker").hotkey(" ")).kid(self.speaker.voice()),
            ),
        );
        let chosen: Vec<&str> = d.keyword.split_whitespace().collect();
        let mut n = 0;
        let sounds = div().class("sounds").kids(sounds(w).into_iter().map(|(c, s)| {
            let words = alike(&s.base);
            let chips: Vec<Node<Msg>> = words
                .iter()
                .map(|x| {
                    n += 1;
                    btn(*x).class("quiet").id(format!("like-{n}")).pressed(chosen.contains(x)).on_click(Msg::Suggest(x))
                })
                .collect();
            let none = when(chips.is_empty(), || span().class("muted").text("No suggestion for this sound."));
            let shown = if c.is_empty() {
                span().class("zh").zh().text(s.zhuyin())
            } else {
                zh::chars(&c, std::slice::from_ref(&s), vx.ruby.always()).zh()
            };
            div().class("sound").kid(shown.class("syl")).kid(div().class("row").kids(chips).kid(none))
        }));
        let keyword = div()
            .class("wide block")
            .kid(h3("1. A word that sounds like it"))
            .kid(p("Press an English word that is close in sound, or write your own.").class("muted"))
            .kid(sounds)
            .kid(
                div()
                    .class("field")
                    .kid(el("label").attr("for", "keyword").text("Keyword"))
                    .kid(
                        field("Keyword", d.keyword.clone())
                            .id("keyword")
                            .attr("maxlength", "80")
                            .class_if(self.missing == Some(Missing::Both), "wrong")
                            .on_input(Msg::Keyword),
                    )
                    .kid(when(self.missing == Some(Missing::Both), || p("Nothing is written here yet.").class("badc"))),
            );
        let join = match d.keyword.trim() {
            "" => format!("Describe one picture with \u{201c}{}\u{201d} in it.", w.en),
            k => format!("Describe one picture with \u{201c}{k}\u{201d} and \u{201c}{}\u{201d} in it.", w.en),
        };
        let story = div().class("wide block").kid(h3("2. Join it to the meaning")).kid(p(join).class("muted").id("join")).kid(
            div()
                .class("field")
                .kid(el("label").attr("for", "story").text("Picture or story"))
                .kid(
                    area("Picture or story", d.story.clone())
                        .id("story")
                        .attr("maxlength", "500")
                        .class_if(self.missing.is_some(), "wrong")
                        .on_input(Msg::Story),
                )
                .kid(when(self.missing.is_some(), || p("Nothing is written here yet.").class("badc"))),
        );
        let body = div().class("scene top left").kid(word).kid(self.parts(vx, w)).kid(keyword).kid(story);
        let save = btn("Save").class("go").id("save").hotkey("Enter").on_click(Msg::Save);
        let other = btn("Other word").class("btn").id("other").on_click(Msg::Choose);
        let dock = match self.missing {
            Some(m) => verdict(Told::Bad, "Not saved")
                .text(match m {
                    Missing::Both => "There is nothing to save yet. Write a keyword and a picture.",
                    Missing::Story => "The picture is missing. Write what you see when you think of the keyword and the meaning.",
                })
                .button(other)
                .button(save)
                .view(),
            None => {
                let had = vx.notes.get(&w.w).is_some_and(has_aid);
                let remove = when(had, || {
                    btn(if self.sure { "Press again to remove" } else { "Remove" })
                        .class("btn")
                        .class_if(self.sure, "danger")
                        .id("remove")
                        .on_click(Msg::Remove)
                });
                dock("", vec![remove, other, save])
            }
        };
        div().class("play two").kid(body).kid(dock)
    }

    fn saved(&self, vx: &Vx) -> Node<Msg> {
        let Some(w) = vx.env.word(&self.word) else { return empty() };
        let note = vx.notes.get(&w.w).cloned().unwrap_or_default();
        let card = div()
            .class("aid")
            .id("aid")
            .kid(zh::cells(&w.w, &w.syl, vx.ruby.always()))
            .kid(p(w.en.clone()).class("big"))
            .kid(note.keyword.map_or_else(empty, |k| p(k).class("keyword")))
            .kid(note.mnemonic.map_or_else(empty, |m| p(m).class("story")));
        let see = p("Every applet shows it on the dictionary card of this word: ").kid(zh::line(&[Tok::new(&w.w)]).view(vx).class("small"));
        let body = div().class("scene").kid(h2("Saved").class("ask")).kid(card).kid(see).kid(self.list(vx));
        let change = btn("Change it").class("btn").id("change").on_click(Msg::Open(w.w.clone()));
        let next = btn("Pick another word").class("go").id("next").hotkey("Enter").focus_here().on_click(Msg::Choose);
        div().class("play two").kid(body).kid(dock("", vec![change, next]))
    }
}

/// English text of the packs. Characters in it are marked as Chinese.
fn noted(s: &str) -> Node<Msg> {
    let mut out = span();
    let mut run = String::new();
    let mut han = false;
    for c in s.chars().chain(['\0']) {
        let h = ts_kit::lang::script::is_han(c);
        if (h != han || c == '\0') && !run.is_empty() {
            let part = std::mem::take(&mut run);
            out = if han { out.kid(span().zh().text(part)) } else { out.text(part) };
        }
        han = h;
        if c != '\0' {
            run.push(c);
        }
    }
    out
}

ts_kit::applet!(App);
