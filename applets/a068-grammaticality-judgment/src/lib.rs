use ts_kit::packs::{GrammarPack, JudgeItem, text};
use ts_kit::prelude::*;

const NEAR: [(&str, &str); 4] = [("jd-02", "張"), ("jd-15", "是"), ("jd-18", "本"), ("jd-20", "和")];

#[derive(Clone, Debug)]
pub struct Judge(pub JudgeItem);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub fine: Option<bool>,
    pub built: Built,
}

#[derive(Clone, Copy, Debug)]
pub enum Act {
    Say(usize),
    Tiles(TilesMsg),
}

impl Judge {
    pub fn goal(&self) -> Goal {
        let j = &self.0;
        let left = j.t.iter().filter(|t| !t.is_punct()).map(|t| t.w.clone());
        let near = NEAR.iter().filter(|n| n.0 == j.id).map(|n| n.1.to_string());
        Goal::new(&j.show, &j.fix, left.chain(near))
    }
    fn repairs(&self, item: &Said) -> bool {
        !self.0.ok && item.fine == Some(false)
    }
}

impl Task for Judge {
    type Item = Said;
    type Act = Act;
    const META: Meta = Meta {
        no: 68,
        slug: "grammaticality-judgment",
        title: "Right or wrong?",
        how: "Read the sentence and say if it is right. If it has a mistake, build the right sentence from the words below it.",
        packs: &["grammar"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(
        include_str!("../../../crates/ts-kit/src/rounds.css"),
        include_str!("../../../crates/ts-kit/src/sentence.css"),
        include_str!("../../../crates/ts-kit/src/build.css"),
        include_str!("style.css")
    );
    const LEAD: &'static str = "Some of these sentences have a mistake. Say which ones, and repair them.";
    const SIGN: &'static str = "judge";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        Ok(env.pack::<GrammarPack>("grammar")?.judge.into_iter().map(Judge).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn kind(&self) -> usize {
        usize::from(self.0.ok)
    }
    fn letters(&self) -> String {
        format!("{}{}{}", text(&self.0.t), text(&self.0.show), self.0.why)
    }
    fn fresh(&self, rng: &mut Rng) -> Said {
        Said { fine: None, built: if self.0.ok { Built::default() } else { Built::new(&self.goal(), rng) } }
    }
    fn fits(&self, item: &Said) -> bool {
        self.0.ok || item.built.fits(&self.goal())
    }
    fn act(&self, item: &mut Said, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Say(i) if item.fine.is_none() => {
                item.fine = Some(i == 0);
                if self.repairs(item) {
                    cx.sfx(Sfx::Pick);
                    cx.announce("Yes, there is a mistake. Build the right sentence.");
                    cx.focus(item.built.tiles.bank.first().map_or("check".into(), |i| format!("tile-{i}")));
                }
                !self.repairs(item)
            }
            Act::Tiles(m) if self.repairs(item) => {
                item.built.update(&self.goal(), m, cx);
                false
            }
            _ => false,
        }
    }
    fn checks(&self, item: &Said) -> bool {
        self.repairs(item)
    }
    fn ready(&self, item: &Said) -> bool {
        item.fine.is_some() && (!self.repairs(item) || !item.built.tiles.row.is_empty())
    }
    fn judge(&self, item: &mut Said) -> Answer {
        if self.repairs(item) {
            return item.built.check(&self.goal());
        }
        let say = |fine: bool| if fine { "right" } else { "a mistake" };
        let fine = item.fine.unwrap_or(false);
        Answer::new(fine == self.0.ok, say(fine), say(self.0.ok)).focus("next", "next")
    }

    fn ask(&self, item: &Said, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let j = &self.0;
        let line = || zh::line(&j.t).view(vx);
        let task = div().class("task");
        if self.repairs(item) {
            return task
                .kid(h2(if told.is_some() { "It had a mistake" } else { "Yes, there is a mistake. Now repair it." }).class("ask"))
                .kid(div().class("first").kid(line().class("small")).kid(p(j.en.clone()).class("muted")))
                .kid(item.built.board(vx, &self.goal(), told, "", |m| RoundMsg::Do(Act::Tiles(m))));
        }
        let mut list = options("Is this sentence right?", |i| RoundMsg::Do(Act::Say(i))).chosen(item.fine.map(|f| usize::from(!f)));
        list = list.words("Right").words("Wrong");
        if told.is_some() {
            list = list.reveal(&[usize::from(!j.ok)]);
        }
        let head = match told {
            None => "Is this sentence right?",
            Some(_) if j.ok => "This sentence is right",
            Some(_) => "This sentence has a mistake",
        };
        let differs = |k: usize| if j.t.iter().any(|t| t.w == j.show[k].w) { "" } else { "hit" };
        let repaired = when(told.is_some() && !j.ok, || {
            div().class("lines").kid(
                div()
                    .class("said")
                    .kid(span().class("muted").text("Say it like this:"))
                    .kid(zh::line(&j.show).mark(&differs).view(vx).class("small")),
            )
        });
        task.kid(h2(head).class("ask"))
            .kid(div().class("whole").kid(line()).kid(p(j.en.clone()).class("means")))
            .kid(list.view())
            .kid(repaired)
    }
    fn head(&self, item: &Said, right: bool) -> String {
        match (right, self.repairs(item), self.0.ok) {
            (true, ..) => "Right",
            (false, true, _) => "Compare the two",
            (false, false, true) => "This one is right",
            _ => "There is a mistake in it",
        }
        .into()
    }
    fn why(&self, _item: &Said, _right: bool) -> String {
        self.0.why.clone()
    }
    fn line(&self) -> Vec<Tok> {
        if self.0.ok { self.0.t.clone() } else { self.0.show.clone() }
    }
    fn meaning(&self) -> String {
        self.0.en.clone()
    }
}

pub type App = Rounds<Judge>;

ts_kit::applet!(App);
