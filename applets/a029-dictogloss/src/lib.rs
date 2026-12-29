use ts_kit::marking::{self, At, Finder, Want};
use ts_kit::packs::{Passage, SentencePack, text};
use ts_kit::prelude::*;
use ts_kit::typed::{Look, Typed, TypedMsg};

#[derive(Clone)]
pub struct Story {
    pub p: Passage,
    wants: Rc<Vec<Vec<Want>>>,
    finder: Rc<Finder>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub writing: bool,
    pub notes: String,
    pub typed: Typed,
    pub found: BTreeSet<At>,
    #[serde(skip)]
    pub tale: Tale,
}

#[derive(Clone, Debug)]
pub enum Act {
    Tale(TaleMsg),
    Notes(String),
    Write,
    Listen,
    Typed(TypedMsg),
}

fn tale(m: TaleMsg) -> RoundMsg<Act> {
    RoundMsg::Do(Act::Tale(m))
}

impl Story {
    pub fn words(&self) -> usize {
        self.p.lines.iter().flat_map(|l| &l.t).filter(|t| !t.is_punct()).count()
    }

    pub fn found(&self, typed: &str) -> BTreeSet<At> {
        self.finder.found(&self.wants, typed)
    }
}

impl Task for Story {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 29,
        slug: "dictogloss",
        title: "Retell the story",
        how: "Listen to a short story and take notes in any language. Then write the story again in your own words, in characters, pinyin or Zhuyin, and compare it with the original.",
        packs: &["sentences"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(
        include_str!("../../../crates/ts-kit/src/rounds.css"),
        include_str!("../../../crates/ts-kit/src/tale.css"),
        include_str!("style.css")
    );
    const LEAD: &'static str = "Listen to a short story and take notes. Then write it again in your own words.";
    const SIGN: &'static str = "headphones";
    const SKILL: Skill = Skill::Produce;
    const ROUND: usize = 2;
    const HEARD: bool = true;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let pack = env.pack::<SentencePack>("sentences")?;
        let every = pack.sentences.iter().flat_map(|s| &s.t).chain(pack.passages.iter().flat_map(|p| &p.lines).flat_map(|l| &l.t));
        let finder = Rc::new(Finder::new(env, every));
        let all = pack.passages;
        let wants = |p: &Passage| Rc::new(p.lines.iter().map(|l| marking::wants(env, &l.t)).collect());
        Ok(all.into_iter().map(|p| Story { wants: wants(&p), p, finder: finder.clone() }).collect())
    }
    fn id(&self) -> &str {
        &self.p.id
    }
    fn letters(&self) -> String {
        self.p.lines.iter().map(|l| text(&l.t)).collect()
    }
    fn fresh(&self, _rng: &mut Rng) -> Item {
        Item::default()
    }
    fn fits(&self, item: &Item) -> bool {
        item.found.iter().all(|(l, k)| self.p.lines.get(*l).is_some_and(|l| *k < l.t.len()))
    }
    fn clips(&self, _item: &Item, env: &Env) -> Option<Vec<Clip>> {
        tale::clips(&self.p, env)
    }
    fn opened(&self, item: &mut Item, cx: &mut Cx<Of<Self>>) {
        item.tale.update(&self.p, TaleMsg::Play, cx, tale);
        cx.focus("speaker");
    }
    fn act(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Tale(m) => item.tale.update(&self.p, m, cx, tale),
            Act::Notes(t) => item.notes = t,
            Act::Write => {
                item.writing = true;
                item.tale.speaker.stop(cx);
                cx.focus("answer");
            }
            Act::Listen => {
                item.writing = false;
                cx.focus("speaker");
            }
            Act::Typed(m) => item.typed.update(m),
        }
        false
    }
    fn after(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) {
        if let Act::Tale(m) = act {
            item.tale.update(&self.p, m, cx, tale);
        }
    }
    fn checks(&self, item: &Item) -> bool {
        item.writing
    }
    fn ready(&self, item: &Item) -> bool {
        item.writing && !item.typed.is_empty()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        item.found = self.found(&item.typed.text);
        let story = self.p.lines.iter().map(|l| text(&l.t)).collect::<String>();
        Answer::new(item.found.len() * 2 >= self.words(), &item.typed.text, story).focus("next", "story")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let title = h2(self.p.title_en.clone()).class("ask");
        if told.is_some() {
            let lines = self.p.lines.iter().enumerate().map(|(l, line)| {
                let mark = |k: usize| if item.found.contains(&(l, k)) { "hit" } else { "" };
                div()
                    .class("proof")
                    .kid(item.tale.hear(l, tale))
                    .kid(div().kid(zh::line(&line.t).mark(&mark).view(vx).class("small")).kid(p(line.en.clone()).class("muted")))
            });
            return div()
                .class("task results")
                .kid(title)
                .kid(div().class("mine").kid(h3("What you wrote")).kid(p("").kid(zh::mixed(item.typed.text.trim()))))
                .kid(div().class("story").id("story").kid(h3("The story")).kids(lines));
        }
        if !item.writing {
            return div().class("task").kid(title).kid(item.tale.player(&self.p, tale)).kid(
                div()
                    .class("col wide field")
                    .kid(el("label").attr("for", "notes").text("Your notes, in any language"))
                    .kid(area("Your notes, in any language", item.notes.clone()).id("notes").on_input(|t| RoundMsg::Do(Act::Notes(t)))),
            );
        }
        let notes = item.notes.trim();
        div()
            .class("task")
            .kid(title)
            .kid(when(!notes.is_empty(), || div().class("mine").kid(h3("Your notes")).kid(p("").kid(zh::mixed(notes)))))
            .kid(item.typed.view(
                vx,
                Look::new("Tell the story in your own words").hint("Characters, pinyin or Zhuyin").zh().long().keys(),
                |m| RoundMsg::Do(Act::Typed(m)),
            ))
    }
    fn more(&self, item: &Item) -> Vec<Node<Of<Self>>> {
        if item.writing {
            vec![btn("Listen again").class("btn").id("listen").on_click(RoundMsg::Do(Act::Listen))]
        } else {
            vec![btn("Write the story").class("go").id("write").key("go").on_click(RoundMsg::Do(Act::Write))]
        }
    }
    fn head(&self, item: &Item, _right: bool) -> String {
        format!("You used {} of the {} words", item.found.len(), self.words())
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        "Other words can be right too. Compare the two texts line by line.".into()
    }
    fn line(&self) -> Vec<Tok> {
        self.p.lines[0].t.clone()
    }
    fn meaning(&self) -> String {
        self.p.lines[0].en.clone()
    }
}

pub type App = Rounds<Story>;

ts_kit::applet!(App);
