use ts_kit::marking::{self, At, Finder, Want};
use ts_kit::packs::{PicturePack, PicturePrompt, text};
use ts_kit::prelude::*;
use ts_kit::typed::{Look, Typed, TypedMsg};

#[derive(Clone)]
pub struct Scene {
    pub p: PicturePrompt,
    pub svg: Rc<str>,
    pub alt: String,
    pub useful: Vec<Tok>,
    wants: Rc<Vec<Vec<Want>>>,
    words: Rc<Vec<Vec<Want>>>,
    finder: Rc<Finder>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub typed: Typed,
    pub used: BTreeSet<usize>,
    pub found: BTreeSet<At>,
}

impl Scene {
    pub fn uses(&self, typed: &str) -> BTreeSet<usize> {
        self.finder.found(&self.words, typed).into_iter().map(|at| at.0).collect()
    }
    fn enough(&self, item: &Item) -> bool {
        item.used.len() * 2 >= self.useful.len()
    }
}

impl Task for Scene {
    type Item = Item;
    type Act = TypedMsg;
    const META: Meta = Meta {
        no: 38,
        slug: "picture-description",
        title: "Describe the picture",
        how: "Look at the picture and write what you see, in characters, pinyin or Zhuyin. The words above the box are useful for it, and each one turns green when you have used it. Then compare what you wrote with model sentences.",
        packs: &["pictures"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Write what you see in a picture, with the help of a few useful words.";
    const SIGN: &'static str = "eye";
    const SKILL: Skill = Skill::Produce;
    const ROUND: usize = 3;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let mut pack = env.pack::<PicturePack>("pictures")?;
        let prompts = std::mem::take(&mut pack.prompts);
        let finder = Rc::new(Finder::new(env, prompts.iter().flat_map(|p| &p.model).flat_map(|l| &l.t)));
        let of = |p: PicturePrompt| {
            let scene = pack.pictures.get(&p.picture)?;
            let model = || p.model.iter().flat_map(|l| &l.t);
            let useful: Vec<Tok> =
                p.targets.iter().map(|w| model().find(|t| t.w == *w).cloned().unwrap_or_else(|| Tok::new(w.as_str()))).collect();
            Some(Scene {
                svg: scene.svg.as_str().into(),
                alt: scene.alt.clone(),
                wants: Rc::new(p.model.iter().map(|l| marking::wants(env, &l.t)).collect()),
                words: Rc::new(useful.iter().map(|t| marking::wants(env, std::slice::from_ref(t))).collect()),
                finder: finder.clone(),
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
    fn fits(&self, item: &Item) -> bool {
        item.used.iter().all(|i| *i < self.useful.len()) && item.found.iter().all(|(l, _)| *l < self.p.model.len())
    }
    fn act(&self, item: &mut Item, m: TypedMsg, _cx: &mut Cx<Of<Self>>) -> bool {
        item.typed.update(m);
        item.used = self.uses(&item.typed.text);
        false
    }
    fn ready(&self, item: &Item) -> bool {
        !item.typed.is_empty()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let found = self.finder.found(&self.wants, &item.typed.text);
        let said: BTreeSet<&str> = found.iter().map(|(l, k)| self.p.model[*l].t[*k].w.as_str()).collect();
        let all = self.p.model.iter().enumerate().flat_map(|(l, line)| line.t.iter().enumerate().map(move |(k, t)| ((l, k), t)));
        item.found = all.filter(|(_, t)| said.contains(t.w.as_str())).map(|(at, _)| at).collect();
        Answer::new(self.enough(item), &item.typed.text, self.p.targets.join(" ")).focus("next", "model")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let scene = picture(self.svg.clone(), self.alt.clone()).class("scene-pic");
        let ask = h2(self.p.ask.clone()).class("ask");
        if told.is_some() {
            let lines = self.p.model.iter().enumerate().map(|(l, line)| {
                let mark = |k: usize| if item.found.contains(&(l, k)) { "hit" } else { "" };
                div().kid(zh::line(&line.t).mark(&mark).view(vx).class("small")).kid(p(line.en.clone()).class("muted"))
            });
            return div().class("task results two").kid(div().class("left").kid(ask).kid(scene)).kid(
                div()
                    .class("right")
                    .kid(div().class("mine").kid(h3("What you wrote")).kid(p("").kid(zh::mixed(item.typed.text.trim()))))
                    .kid(div().class("model").id("model").kid(h3("Model sentences")).kids(lines)),
            );
        }
        let chip = |(i, t): (usize, &Tok)| {
            let on = item.used.contains(&i);
            let en = t.en.clone().unwrap_or_else(|| vx.env.gloss(t));
            span()
                .class("use")
                .class_if(on, "on")
                .role("listitem")
                .kid(zh::line(std::slice::from_ref(t)).plain().view(vx).class("small"))
                .kid(span().class("en").text(en))
                .kid(when(on, || span().class("sr").text("used")))
        };
        let useful = div().class("useful").role("list").aria("Useful words").kids(self.useful.iter().enumerate().map(chip));
        let look = Look::new("Describe the picture").hint("Characters, pinyin or Zhuyin").zh().long().keys();
        div().class("task two").kid(div().class("left").kid(ask).kid(scene)).kid(div().class("right").kid(useful).kid(item.typed.view(
            vx,
            look,
            RoundMsg::Do,
        )))
    }
    fn note(&self, item: &Item) -> String {
        if item.typed.is_empty() { String::new() } else { format!("{} of {} useful words used", item.used.len(), self.useful.len()) }
    }
    fn head(&self, item: &Item, _right: bool) -> String {
        format!("You used {} of the {} useful words", item.used.len(), self.useful.len())
    }
    fn why(&self, _item: &Item, _right: bool) -> String {
        "Words that you also used are green. Other sentences can be right too.".into()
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
