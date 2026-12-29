use ts_kit::diff;
use ts_kit::marking::{self, At, Finder, Want};
use ts_kit::packs::{Sentence, SentencePack, text};
use ts_kit::prelude::*;
use ts_kit::typed::{Look, Typed, TypedMsg};

const LONGEST: usize = 12;

#[derive(Clone)]
pub struct Free {
    pub s: Sentence,
    pub orders: Vec<Vec<Tok>>,
    wants: Rc<Vec<Vec<Want>>>,
    finder: Rc<Finder>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub typed: Typed,
    pub beside: bool,
    pub same: Option<bool>,
    pub order: usize,
    pub found: BTreeSet<At>,
}

#[derive(Clone, Debug)]
pub enum Act {
    Typed(TypedMsg),
    Compare,
    Same(bool),
}

impl Free {
    fn accept(&self) -> Vec<String> {
        self.orders.iter().map(|o| text(o)).collect()
    }
    fn exact(&self, typed: &str) -> bool {
        self.wants.iter().any(|want| self.finder.exact(want, typed))
    }
}

impl Task for Free {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 42,
        slug: "free-translation",
        title: "Translate and compare",
        how: "Write the sentence in Chinese in your own way, in characters, pinyin or Zhuyin. Then see it beside a model and decide if yours says the same. There is often more than one right way.",
        packs: &["sentences"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str = "Say an English sentence in Chinese in your own words, then hold it beside a model.";
    const SIGN: &'static str = "pencil";
    const SKILL: Skill = Skill::Produce;
    const ROUND: usize = 6;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let pack = env.pack::<SentencePack>("sentences")?;
        let finder = Rc::new(Finder::new(env, pack.sentences.iter().flat_map(|s| &s.t)));
        let of = |s: Sentence| {
            let words: Vec<Tok> = s.words().into_iter().cloned().collect();
            let end = s.t.last().filter(|t| t.is_punct()).cloned();
            let order = |o: &Vec<usize>| -> Option<Vec<Tok>> {
                let mut out: Vec<Tok> = o.iter().map(|i| words.get(*i).cloned()).collect::<Option<_>>()?;
                out.extend(end.clone());
                Some(out)
            };
            let orders: Vec<Vec<Tok>> = std::iter::once(s.t.clone()).chain(s.orders.iter().filter_map(order)).collect();
            let wants = orders.iter().map(|o| marking::wants(env, o)).collect();
            Free { orders, wants: Rc::new(wants), finder: finder.clone(), s }
        };
        Ok(pack.sentences.into_iter().filter(|s| s.words().len() <= LONGEST).map(of).collect())
    }
    fn id(&self) -> &str {
        &self.s.id
    }
    fn kind(&self) -> usize {
        usize::from(self.s.level)
    }
    fn letters(&self) -> String {
        text(&self.s.t)
    }
    fn fresh(&self, _rng: &mut Rng) -> Item {
        Item::default()
    }
    fn fits(&self, item: &Item) -> bool {
        item.order < self.orders.len() && item.same.is_none_or(|_| item.beside)
    }
    fn act(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Typed(m) if !item.beside => item.typed.update(m),
            Act::Compare if !item.beside && !item.typed.is_empty() => {
                let all = self.accept();
                let near = diff::nearest(&item.typed.text, &all);
                item.order = all.iter().position(|o| o == near).unwrap_or(0);
                item.found = self.finder.found(&self.wants[item.order..=item.order], &item.typed.text);
                item.beside = true;
                item.same = self.exact(&item.typed.text).then_some(true);
                if item.same.is_none() {
                    cx.focus("same");
                    cx.announce("Here is a model. Does yours say the same?");
                }
            }
            Act::Same(yes) if item.beside => item.same = Some(yes),
            _ => {}
        }
        item.same.is_some()
    }
    fn checks(&self, _item: &Item) -> bool {
        false
    }
    fn ready(&self, item: &Item) -> bool {
        item.same.is_some()
    }
    fn judge(&self, item: &mut Item) -> Answer {
        Answer::new(item.same == Some(true), &item.typed.text, text(&self.s.t)).error(ErrorType::Order)
    }

    fn ask(&self, item: &Item, vx: &Vx, _told: Option<bool>) -> Node<Of<Self>> {
        let head = h2("Say this in Chinese").class("ask");
        let en = p(self.s.en.clone()).class("meaning");
        let task = div().class("task").kid(head).kid(en);
        if !item.beside {
            let look = Look::new("Your sentence").hint("Characters, pinyin or Zhuyin").zh().long().keys();
            return task.kid(item.typed.view(vx, look, |m| RoundMsg::Do(Act::Typed(m))));
        }
        let mark = |k: usize| if item.found.contains(&(0, k)) { "hit" } else { "" };
        task.kid(
            div()
                .class("beside")
                .kid(div().class("half").kid(h3("Yours")).kid(p("").class("typed").kid(zh::mixed(item.typed.text.trim()))))
                .kid(div().class("half").kid(h3("A model")).kid(zh::line(&self.orders[item.order]).mark(&mark).view(vx))),
        )
    }
    fn note(&self, item: &Item) -> String {
        if item.beside { "Does yours say the same? Words that you also used are green.".into() } else { String::new() }
    }
    fn more(&self, item: &Item) -> Vec<Node<Of<Self>>> {
        if item.beside {
            vec![
                btn("Not yet").class("btn").id("not").on_click(RoundMsg::Do(Act::Same(false))),
                btn("It says the same").class("go").id("same").key("same").on_click(RoundMsg::Do(Act::Same(true))),
            ]
        } else {
            let compare = btn("Compare").class("go").id("check").key("go").hotkey("Enter").disabled(item.typed.is_empty());
            vec![compare.on_click(RoundMsg::Do(Act::Compare))]
        }
    }
    fn head(&self, item: &Item, right: bool) -> String {
        match right {
            true if self.exact(&item.typed.text) => "The same as the model".into(),
            true => "It says the same".into(),
            false => "One to try again".into(),
        }
    }
    fn why(&self, item: &Item, _right: bool) -> String {
        let other = self.orders.iter().enumerate().find(|(i, _)| *i != item.order).map(|(_, o)| text(o));
        other.map_or(String::new(), |o| format!("You can also say {o}"))
    }
    fn line(&self) -> Vec<Tok> {
        self.s.t.clone()
    }
    fn meaning(&self) -> String {
        self.s.en.clone()
    }
}

pub type App = Rounds<Free>;

ts_kit::applet!(App);
