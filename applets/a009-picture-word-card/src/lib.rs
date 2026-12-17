//! Picture-word card: look at a drawing, hear the word, say it, turn the card, and say
//! whether you knew it. Only words for things that can be seen have a card here.

use ts_kit::packs::{Picture, PicturePack};
use ts_kit::prelude::*;

pub const ROUND: usize = 8;
/// A card that was not known comes back after this many others.
const BACK_AFTER: usize = 3;

/// When the learner hears the word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hear {
    /// As soon as the picture is there.
    #[default]
    Once,
    /// Only when the button is pressed.
    Asked,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    hear: Hear,
    run: Run,
    turned: bool,
    heard: u32,
}

pub struct App {
    pub run: Run,
    pub hear: Hear,
    /// The side with the word is up.
    pub turned: bool,
    speaker: Speaker,
    /// How often the word was played before the card was turned.
    heard: u32,
    /// Drawings by word.
    pictures: BTreeMap<String, Picture>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Hear(Hear),
    Start,
    Play,
    Sound(Sound),
    Turn,
    Knew(bool),
}

/// True for a word that names a thing that can be seen. A word without the tag "concrete"
/// has no picture here, also when the pack has one for it.
pub fn can_be_seen(w: &Word) -> bool {
    w.has_tag("concrete") && !w.has_tag("abstract") && !w.has_tag("function") && (w.pos.is_empty() || w.pos == "noun")
}

impl App {
    pub fn picture(&self, w: &Word) -> Option<&Picture> {
        if can_be_seen(w) { self.pictures.get(&w.w) } else { None }
    }
    /// The word on the card.
    pub fn word<'a>(&self, env: &'a Env) -> Option<&'a Word> {
        env.words.iter().find(|w| w.id == self.run.id())
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        if let Some(w) = self.word(&env) {
            self.speaker.play(cx, Play::one(env.clip_word(w)), Msg::Sound);
            if !self.turned {
                self.heard += 1;
            }
        }
    }
    fn show(&mut self, cx: &mut Cx<Msg>) {
        self.turned = false;
        self.heard = 0;
        self.speaker.reset();
        if self.hear == Hear::Once {
            self.say(cx);
        } else {
            cx.hush();
        }
        cx.focus("turn");
    }
    /// Whether the word on the card came up before in this round.
    fn again(&self) -> bool {
        self.run.ids[..self.run.at()].iter().any(|i| i == self.run.id())
    }
    fn judge(&mut self, knew: bool, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let (Some(w), Stage::Ask, true) = (self.word(&env), self.run.stage, self.turned) else { return };
        let again = self.again();
        // The learner judges the card, so "Not yet" must not sound like a mistake. The round
        // is told to skip, which is silent, and then gets the real mark.
        let ms = self.run.judge(cx, Mark::Skip, "card");
        if let Some(m) = self.run.marks.last_mut() {
            *m = match (knew, again) {
                (true, false) => Mark::Right,
                (true, true) => Mark::Half,
                (false, _) => Mark::Wrong,
            };
        }
        if knew {
            self.run.streak += 1;
            self.run.best = self.run.best.max(self.run.streak);
            feel::right(cx, "card", self.run.streak);
        } else {
            cx.sfx(Sfx::Whoosh);
        }
        // A word that was named before it was heard came from memory.
        let skill = if self.heard == 0 { Skill::Recall } else { Skill::Recognise };
        let r = Scored::new(&w.id).right(knew).error((!knew).then_some(ErrorType::Meaning)).ms(ms).word(&w.w).skill(skill);
        cx.result(r.with("mode", "self-check").with("replays", self.heard).with("again", again));
        if !knew && !again {
            self.run.again(BACK_AFTER);
        }
        let (first, n) = self.first();
        if self.run.next(cx, json!({ "words": n, "knownAtFirst": first })) {
            self.turned = false;
            self.heard = 0;
            cx.hush();
        } else {
            self.show(cx);
        }
    }
    /// How many words were known the first time they came up, and how many words there were.
    fn first(&self) -> (usize, usize) {
        let words: BTreeSet<&String> = self.run.ids.iter().collect();
        (self.run.count(Mark::Right), words.len())
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 9,
        slug: "picture-word-card",
        title: "Picture-word card",
        how: "Look at the picture and listen to the word. Say it aloud, then turn the card and say whether you knew it.",
        packs: &["pictures"],
        states: &["idle", "card", "flipped", "done", "error"],
        note: "Caution: pictures are used only for things that can be seen. A picture can make a word feel known before it is, so use these cards sparingly and test the same words without pictures too.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: PicturePack = cx.env.pack("pictures")?;
        let pictures = pack.pictures.into_values().filter_map(|p| Some((p.w.clone()?, p))).collect();
        let mut app = App {
            run: Run::default(),
            hear: cx.env.option("hear", Hear::default()),
            turned: false,
            speaker: Speaker::default(),
            heard: 0,
            pictures,
        };
        if !cx.env.words.iter().any(|w| app.picture(w).is_some()) {
            return Err(Fault::pack("pictures", "no word in the list is tagged \"concrete\" and has a picture"));
        }
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.run.ids.iter().all(|id| cx.env.words.iter().any(|w| w.id == *id && app.picture(w).is_some()))
        {
            (app.hear, app.run, app.turned, app.heard) = (s.hear, s.run, s.turned, s.heard);
            app.run.resume(cx.now);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Hear(h) => self.hear = h,
            Msg::Start => {
                let n = cx.env.option("rounds", ROUND).max(1);
                let words = pick::words(cx, n, |w| self.picture(w).is_some());
                self.run = Run::start(words.into_iter().map(|w| w.id).collect(), cx.now);
                self.show(cx);
            }
            Msg::Play => self.say(cx),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Turn if self.run.stage == Stage::Ask && !self.turned => {
                self.turned = true;
                cx.sfx(Sfx::Whoosh);
                cx.buzz(12);
                // A learner who has not heard the word yet hears it with its characters.
                if self.heard == 0 {
                    self.say(cx);
                }
            }
            Msg::Turn => {}
            Msg::Knew(yes) => self.judge(yes, cx),
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("Look at a picture and say the word in Chinese. Then turn the card to check.", Msg::Start)
                .mark(vx, "圖", "ㄊㄨˊ", "picture")
                .kid(choice(
                    "You hear the word",
                    vec![
                        ("With the picture".into(), self.hear == Hear::Once, Msg::Hear(Hear::Once)),
                        ("When you press Play".into(), self.hear == Hear::Asked, Msg::Hear(Hear::Asked)),
                    ],
                ))
                .view(),
            Stage::Done => self.done(vx),
            _ => self.card(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Done => "done",
            _ if self.turned => "flipped",
            _ => "card",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { hear: self.hear, run: self.run.clone(), turned: self.turned, heard: self.heard })
    }
}

impl App {
    fn card(&self, vx: &Vx) -> Node<Msg> {
        let Some(w) = self.word(vx.env) else { return empty() };
        let Some(pic) = self.picture(w) else { return empty() };
        let front = button()
            .class("side front")
            .id("face")
            .aria(format!("Picture: {} Turn the card", pic.alt))
            .kid(picture(pic.svg.as_str(), ""))
            .disabled(self.turned)
            .attr_if(self.turned, "aria-hidden", "true")
            .on_click(Msg::Turn);
        // The word is not in the page before the card is turned.
        let back = when(self.turned, || {
            div()
                .class("side back")
                .kid(picture(pic.svg.as_str(), pic.alt.clone()))
                .kid(zh::cells(&w.w, &w.syl, vx.ruby.always()).style(format!("--n:{}", w.w.chars().count())))
                .kid(p(w.en.clone()).class("big"))
                .kid(when(!w.mw.is_empty(), || p("Measure word: ").class("muted").kid(span().zh().text(w.mw.join("、")))))
        });
        // Each card is a new element, so it comes in with its picture up and does not turn back.
        let card = div()
            .class("turner")
            .key(format!("{}-{}", w.id, self.run.at()))
            .id("card")
            .kid(div().class("leaf").class_if(self.turned, "turned").kid(front).kid(back));
        let sound =
            div().class("row mid").kid(self.speaker.small("Play the word", Msg::Play).id("speaker").hotkey(" ")).kid(self.speaker.voice());
        let ask = if self.turned { "Did you know this word?" } else { "What is this in Chinese?" };
        let body = div().class("scene").kid(h2(ask).class("ask")).kid(card).kid(sound);
        let dock = if self.turned {
            let note = if self.again() { "" } else { "Cards you did not know come back once." };
            let key = |n: &'static str| span().class("key-no").hidden_from_readers().text(n);
            dock(
                note,
                vec![
                    button().class("btn half").id("no").hotkey("1").kid(key("1")).text("Not yet").on_click(Msg::Knew(false)),
                    button().class("btn half").id("yes").hotkey("2").kid(key("2")).text("I knew it").on_click(Msg::Knew(true)),
                ],
            )
        } else {
            dock(
                "Say the word aloud first.",
                vec![btn("Turn the card").class("go").id("turn").hotkey("Enter").focus_here().on_click(Msg::Turn)],
            )
        };
        screen::scene(self.run.strip(), body, dock)
    }

    fn done(&self, vx: &Vx) -> Node<Msg> {
        let (first, n) = self.first();
        let rows = self.run.missed().into_iter().filter_map(|id| vx.env.words.iter().find(|w| w.id == id));
        end(&self.run, Msg::Start)
            .score(format!("You knew {first} of {n} words at first"))
            .share(first as f32 / n.max(1) as f32)
            .kid(p("You saw a picture with every word here. Try the same words without pictures in another applet.").class("muted"))
            .review("Look at these again", rows.map(|w| self.row(vx, w)).collect())
            .view()
    }

    fn row(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let pic = self.picture(w).map_or_else(empty, |x| picture(x.svg.as_str(), ""));
        span().class("row grow thumb").kid(pic).kid(screen::word_row(vx, &w.w, &w.en))
    }
}

ts_kit::applet!(App);
