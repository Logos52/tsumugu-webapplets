mod pairs;

pub use pairs::sentences;
use pairs::{closest, joined};
use ts_kit::grammar::Checker;
use ts_kit::hints::{self, Hints};
use ts_kit::lang::syllable::join_pinyin;
use ts_kit::marking::{self, Finder, Want};
use ts_kit::packs::{PicturePack, PicturePrompt, text};
use ts_kit::prelude::*;
use ts_kit::typed::{Look, Typed, TypedMsg};

const SHORT: [(&str, &str); 20] = [
    ("把", "for things with handles"),
    ("在", "at, in, on"),
    ("左邊", "on the left"),
    ("右邊", "on the right"),
    ("上面", "on top"),
    ("旁邊", "next to"),
    ("中間", "in the middle"),
    ("塊", "for pieces"),
    ("前面", "in front"),
    ("後面", "behind"),
    ("張", "for tables, chairs"),
    ("扇", "for doors, windows"),
    ("個", "for people, things"),
    ("輛", "for cars, bicycles"),
    ("雙", "a pair of"),
    ("顆", "for small round things"),
    ("根", "for long thin things"),
    ("間", "for rooms, shops"),
    ("杯", "a cup of"),
    ("盤", "a plate of"),
];

const SMALL: [&str; 17] = ["有", "在", "的", "一", "和", "裡", "上", "還", "還有", "都", "著", "兩", "三", "四", "五", "了", "下"];

#[derive(Clone)]
pub struct Scene {
    pub p: PicturePrompt,
    pub svg: Rc<str>,
    pub alt: String,
    pub useful: Vec<Tok>,
    short: Rc<Vec<String>>,
    wants: Rc<Vec<Vec<Want>>>,
    weighs: Rc<BTreeMap<String, u32>>,
    words: Rc<Vec<Vec<Want>>>,
    finder: Rc<Finder>,
    checker: Rc<Checker>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub typed: Typed,
    #[serde(default)]
    pub hints: Hints,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Type(TypedMsg),
    Fine(usize),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Beside {
    pub to: Vec<Vec<String>>,
    pub alone: Vec<String>,
}

fn of_place(env: &Env, w: &str) -> bool {
    w == "在" || env.lex.get(w).is_some_and(|e| e.pos.as_deref() == Some("place"))
}

fn weight(env: &Env, w: &str) -> u32 {
    let counts = w == "把" || env.lex.get(w).is_some_and(|e| e.pos.as_deref() == Some("measure"));
    if SMALL.contains(&w) {
        1
    } else if counts {
        51
    } else {
        101
    }
}

fn short(env: &Env, t: &Tok) -> String {
    let ours = SHORT.iter().find(|(w, _)| *w == t.w).map(|(_, en)| en.to_string());
    ours.unwrap_or_else(|| env.gloss(t).split(';').next().unwrap_or_default().trim().to_string())
}

impl Scene {
    pub fn uses(&self, typed: &str) -> BTreeSet<usize> {
        self.finder.found(&self.words, typed).into_iter().map(|at| at.0).collect()
    }

    pub fn said(&self, typed: &str) -> BTreeSet<&str> {
        self.finder.found(&self.wants, typed).into_iter().map(|(l, k)| self.p.model[l].t[k].w.as_str()).collect()
    }

    fn shares(&self, l: usize, own: &str) -> u32 {
        let both = self.finder.found(&self.wants[l..=l], own);
        let both: BTreeSet<&str> = both.into_iter().map(|(_, k)| self.p.model[l].t[k].w.as_str()).collect();
        both.into_iter().filter_map(|w| self.weighs.get(w)).sum()
    }

    pub fn beside(&self, typed: &str) -> Beside {
        let lines = 0..self.p.model.len();
        let mut out = Beside { to: lines.clone().map(|_| vec![]).collect(), alone: vec![] };
        for own in sentences(typed) {
            let shares: Vec<u32> = lines.clone().map(|l| self.shares(l, &own)).collect();
            match closest(&shares) {
                Some(l) => out.to[l].push(own),
                None => out.alone.push(own),
            }
        }
        out
    }

    fn same(&self, l: usize, own: &[String]) -> bool {
        matches!(own, [one] if self.finder.exact(&self.wants[l], one))
    }

    fn list<M>(&self, vx: &Vx, used: &BTreeSet<usize>, told: bool) -> Node<M> {
        let word = |(i, t): (usize, &Tok)| {
            let on = used.contains(&i);
            let syl = vx.env.lex.syllables(t);
            let sound = match vx.ruby_for(&t.w) {
                Ruby::Pinyin => span().text(join_pinyin(&syl)),
                Ruby::Zhuyin => span().zh().text(syl.iter().map(Syl::zhuyin).collect::<Vec<_>>().join("\u{2009}")),
                Ruby::None => span(),
            };
            el("li")
                .class_if(on, "used")
                .kid(span().class("h").zh().text(t.w.clone()))
                .kid(span().class("tick").kid(when(on, || icon("check"))))
                .kid(sound.class("rd"))
                .kid(span().class("en").text(self.short[i].clone()))
                .kid(when(on, || span().class("sr").text("used")))
        };
        div()
            .class("words")
            .kid(h3(if told { "Useful words" } else { "Try to use these words" }))
            .kid(el("ul").kids(self.useful.iter().enumerate().map(word)))
    }

    fn compared<M>(&self, vx: &Vx, typed: &str, hints: &Hints) -> Node<M> {
        let said = self.said(typed);
        let Beside { to, alone } = self.beside(typed);
        let row = |label: &'static str, line: Node<M>, en: Option<&str>| {
            div()
                .class("row-of")
                .kid(when(!label.is_empty(), || el("small").text(label)))
                .kid(line)
                .kid(en.map_or_else(empty, |en| p(en.to_string())))
        };
        let own = |own: &[String]| row("You", hints.told(&joined(own)), None);
        let model = |l: usize, label: &'static str| {
            let line = &self.p.model[l];
            let mark = |k: usize| if said.contains(line.t[k].w.as_str()) { "got" } else { "" };
            row(label, zh::line(&line.t).closed().mark(&mark).view(vx), Some(&line.en))
        };
        let pair = || div().class("pair-of");
        let both = |(l, mine): (usize, &Vec<String>)| match mine.as_slice() {
            [] => None,
            mine if self.same(l, mine) => Some(pair().kid(model(l, "Both"))),
            mine => Some(pair().kid(own(mine)).kid(model(l, "Model"))),
        };
        let others: Vec<_> = (0..to.len()).filter(|l| to[*l].is_empty()).map(|l| pair().kid(model(l, ""))).collect();
        let note = p("")
            .class("note")
            .kid(when(!said.is_empty(), || span().text("Words that you used are green.")))
            .text(format!(" {} Other sentences can be right too.", hints.note(typed)));
        div()
            .class("compare")
            .id("model")
            .attr("data-told", "")
            .kid(h3("Compare your sentences with the model"))
            .kid(note)
            .kid(when(!alone.is_empty(), || pair().kids(alone.iter().map(|s| own(std::slice::from_ref(s))))))
            .kids(to.iter().enumerate().filter_map(both))
            .kid(when(!others.is_empty(), || h3("You could also write").class("more")))
            .kids(others)
    }
}

impl Task for Scene {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 38,
        slug: "picture-description",
        title: "Describe the picture",
        how: "Look at the picture and write what you see, in characters, pinyin or Zhuyin. The words beside it are useful for that, and each one gets a tick when you have used it. Check looks for common grammar mistakes, with rules and not with AI. It doesn’t catch everything, so compare your sentences with the model afterwards.",
        packs: &["pictures", "checker"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Write what you see in a picture, with the help of a few useful words.";
    const SIGN: &'static str = "eye";
    const SKILL: Skill = Skill::Produce;
    const ROUND: usize = 3;
    const GRADED: bool = false;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let mut pack = env.pack::<PicturePack>("pictures")?;
        let prompts = std::mem::take(&mut pack.prompts);
        let finder = Rc::new(Finder::new(env, prompts.iter().flat_map(|p| &p.model).flat_map(|l| &l.t)));
        let checker = hints::checker(env)?;
        let of = |p: PicturePrompt| {
            let scene = pack.pictures.get(&p.picture)?;
            let model = || p.model.iter().flat_map(|l| &l.t);
            let word = |w: &String| model().find(|t| t.w == *w).cloned().unwrap_or_else(|| Tok::new(w.as_str()));
            let mut useful: Vec<Tok> = p.targets.iter().map(word).collect();
            useful.sort_by_key(|t| of_place(env, &t.w));
            Some(Scene {
                svg: scene.svg.as_str().into(),
                alt: scene.alt.clone(),
                short: Rc::new(useful.iter().map(|t| short(env, t)).collect()),
                wants: Rc::new(p.model.iter().map(|l| marking::wants(env, &l.t)).collect()),
                weighs: Rc::new(model().map(|t| (t.w.clone(), weight(env, &t.w))).collect()),
                words: Rc::new(useful.iter().map(|t| marking::wants(env, std::slice::from_ref(t))).collect()),
                finder: finder.clone(),
                checker: checker.clone(),
                useful,
                p,
            })
        };
        Ok(prompts.into_iter().filter_map(of).collect())
    }
    fn id(&self) -> &str {
        &self.p.id
    }
    fn letters(&self) -> String {
        self.p.model.iter().map(|l| text(&l.t)).chain(self.p.targets.iter().cloned()).collect()
    }
    fn fresh(&self, _rng: &mut Rng) -> Item {
        Item::default()
    }
    fn fits(&self, _item: &Item) -> bool {
        true
    }
    fn act(&self, item: &mut Item, m: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match m {
            Act::Type(m) => item.typed.update(m),
            Act::Fine(n) => item.hints.is_fine(n, cx),
        }
        false
    }
    fn ready(&self, item: &Item) -> bool {
        !item.typed.is_empty()
    }
    fn holds(&self, item: &mut Item, cx: &mut Cx<Of<Self>>) -> bool {
        let found = item.hints.finds(&self.checker, &item.typed.text);
        if found {
            item.hints.tell(cx);
        }
        found
    }
    fn check_name(&self, item: &Item) -> &'static str {
        item.hints.button(&item.typed.text)
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let enough = self.uses(&item.typed.text).len() * 2 >= self.useful.len();
        Answer::new(enough, &item.typed.text, self.p.targets.join(" "))
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let typed = item.typed.text.as_str();
        let told = told.is_some();
        let task = div().class("task dp").kid(h2(self.p.ask.clone()).class("ask")).kid(
            div().class("top2").kid(picture(self.svg.clone(), self.alt.clone()).class("scene-pic")).kid(self.list(
                vx,
                &self.uses(typed),
                told,
            )),
        );
        if told {
            return task.kid(self.compared(vx, typed, &item.hints));
        }
        let look = Look::new("Write two or three sentences").hint("Characters, pinyin or Zhuyin").zh().boxed().keys();
        task.kid(item.typed.view(vx, look, |m| RoundMsg::Do(Act::Type(m)))).kid(item.hints.view(|n| RoundMsg::Do(Act::Fine(n))))
    }
    fn head(&self, item: &Item, _right: bool) -> String {
        format!("You used {} of the {} words", self.uses(&item.typed.text).len(), self.useful.len())
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        String::new()
    }
    fn line(&self) -> Vec<Tok> {
        self.p.model[0].t.clone()
    }
    fn meaning(&self) -> String {
        self.p.model[0].en.clone()
    }
}

pub type App = Rounds<Scene>;

ts_kit::applet!(App);
