use ts_kit::packs::{Passage, SentencePack, text};
use ts_kit::prelude::*;

type Fact = (usize, &'static str, &'static str);

const FACTS: [(&str, &[Fact]); 10] = [
    (
        "p01",
        &[
            (0, "The speaker got up late.", "The speaker got up early."),
            (1, "There was no time for breakfast.", "The speaker ate breakfast before leaving."),
            (2, "The speaker thought of the umbrella at the station.", "The speaker thought of the umbrella at home."),
            (3, "The shoes got wet.", "The shoes stayed dry."),
        ],
    ),
    (
        "p02",
        &[
            (0, "The speaker went with an older sister.", "The speaker went with a younger brother."),
            (1, "They ate one bowl of noodles.", "They ate two bowls of noodles."),
            (2, "The sister bought a jacket.", "The sister bought a pair of shoes."),
            (3, "They walked for a long time.", "They walked only a little."),
        ],
    ),
    (
        "p03",
        &[
            (0, "The speaker used to take the bus to school.", "The speaker used to walk to school."),
            (1, "Dad bought the bicycle.", "Mom bought the bicycle."),
            (2, "Learning to ride took three days.", "Learning to ride took three weeks."),
            (3, "The ride to school took ten minutes.", "The ride to school took forty minutes."),
        ],
    ),
    (
        "p04",
        &[
            (0, "The cat belongs to a neighbor.", "The cat belongs to the speaker."),
            (1, "They looked in the park for two hours.", "They found the cat in the park."),
            (2, "The sound at the door came in the evening.", "The sound at the door came in the morning."),
            (3, "The cat walked in when the door opened.", "The cat ran away when the door opened."),
            (4, "The cat fell asleep on the sofa.", "The cat fell asleep on the bed."),
        ],
    ),
    (
        "p05",
        &[
            (0, "Guests are coming for dinner.", "The family is going out for dinner."),
            (1, "Mom wanted the living room to be clean.", "Mom wanted the kitchen to be clean."),
            (2, "The speaker took the trash out.", "Dad took the trash out."),
            (3, "The food was on the table when the guests arrived.", "The guests had to wait for the food."),
        ],
    ),
    (
        "p06",
        &[
            (0, "The room is small.", "The room is big."),
            (1, "The desk is next to the window now.", "The desk is next to the door now."),
            (2, "The old magazines went into a box.", "The old magazines went into the trash."),
            (3, "The younger brother helped with the box.", "The older sister helped with the box."),
            (4, "The room looks bigger now.", "The room looks smaller now."),
        ],
    ),
    (
        "p07",
        &[
            (0, "The speaker was not very lucky today.", "The speaker was lucky today."),
            (1, "Somebody took the umbrella in the morning.", "Somebody took the umbrella in the evening."),
            (2, "The classmate forgot to give the pen back.", "The classmate gave the pen back."),
            (3, "It rained on the way home.", "It was sunny on the way home."),
        ],
    ),
    (
        "p08",
        &[
            (0, "The cake was in the refrigerator.", "The cake was on the table."),
            (1, "The older brother says he did not eat it.", "The older brother says he ate it."),
            (2, "The younger sister says she did not eat it.", "The younger sister says she ate it."),
            (3, "There was cake on the dog’s nose.", "There was cake on the sister’s nose."),
            (4, "The dog ate the whole cake.", "The dog left half of the cake."),
        ],
    ),
    (
        "p09",
        &[
            (0, "The speaker leaves home at seven.", "The speaker leaves home at eight."),
            (1, "The metro ride is four stops.", "The metro ride is ten stops."),
            (2, "After the metro it is a walk of five minutes.", "After the metro it is a bus ride of five minutes."),
            (3, "The speaker is at school at about eight.", "The speaker is at school at about nine."),
        ],
    ),
    (
        "p10",
        &[
            (0, "There are two breakfast shops nearby.", "There is only one breakfast shop nearby."),
            (1, "The shop on the left is cheaper.", "The shop on the right is cheaper."),
            (2, "There is no wait at the shop on the right.", "There is always a wait at the shop on the right."),
            (3, "With time in the morning, it is the shop on the left.", "With time in the morning, it is the shop on the right."),
        ],
    ),
];

const ASKED: usize = 4;

#[derive(Clone, Debug)]
pub struct Story {
    pub p: Passage,
    pub facts: &'static [Fact],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub ask: Vec<(usize, bool)>,
    pub said: Vec<Option<bool>>,
    #[serde(skip)]
    pub tale: Tale,
}

#[derive(Clone, Debug)]
pub enum Act {
    Say(usize, bool),
    Tale(TaleMsg),
}

fn tale(m: TaleMsg) -> RoundMsg<Act> {
    RoundMsg::Do(Act::Tale(m))
}
fn word(yes: bool) -> &'static str {
    if yes { "True" } else { "False" }
}

impl Item {
    fn next_open(&self, after: usize) -> Option<usize> {
        let open = |i: &usize| self.said[*i].is_none();
        (after..self.said.len()).find(open).or_else(|| (0..after).find(open))
    }
    fn count(&self) -> usize {
        self.ask.iter().zip(&self.said).filter(|((_, yes), said)| **said == Some(*yes)).count()
    }
}

impl Story {
    fn row(&self, item: &Item, i: usize, vx: &Vx, told: bool) -> Node<Of<Self>> {
        let (fact, yes) = item.ask[i];
        let (line, right, wrong) = self.facts[fact];
        let statement = if yes { right } else { wrong };
        let said = item.said[i];
        if !told {
            let button = |v: bool| {
                btn(word(v))
                    .class("btn say")
                    .id(format!("{}-{i}", if v { "true" } else { "false" }))
                    .aria(format!("{}: {statement}", word(v)))
                    .attr("aria-pressed", if said == Some(v) { "true" } else { "false" })
                    .on_click(RoundMsg::Do(Act::Say(i, v)))
            };
            return div()
                .class("fact")
                .class_if(said.is_some(), "said")
                .id(format!("fact-{i}"))
                .kid(p(statement))
                .kid(div().class("yn").role("group").aria(statement).kid(button(true)).kid(button(false)));
        }
        let hit = said == Some(yes);
        let verdict = if hit { word(yes).to_string() } else { format!("{}. You said {}.", word(yes), word(!yes).to_lowercase()) };
        div()
            .class("fact told")
            .id(format!("fact-{i}"))
            .kid(
                div().class("top").kid(p(statement)).kid(
                    span()
                        .class("was")
                        .class(if hit { "yes" } else { "no" })
                        .kid(icon(if hit { "check" } else { "cross" }))
                        .kid(span().text(verdict)),
                ),
            )
            .kid(div().class("proof").kid(item.tale.hear(line, tale)).kid(
                div().kid(zh::line(&self.p.lines[line].t).view(vx).class("small")).kid(p(self.p.lines[line].en.clone()).class("muted")),
            ))
    }
}

impl Task for Story {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 32,
        slug: "true-false-audio",
        title: "True or false?",
        how: "Listen to a short story. Then say for each sentence if it is true. Play the story as often as you like, or press a part of the line to start from there.",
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
    const LEAD: &'static str = "Listen to a short story, then say what is true and what is not.";
    const SIGN: &'static str = "headphones";
    const SKILL: Skill = Skill::Listen;
    const ROUND: usize = 3;
    const HEARD: bool = true;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let facts = |p: &Passage| FACTS.iter().find(|f| f.0 == p.id).map(|f| f.1);
        let all = env.pack::<SentencePack>("sentences")?.passages;
        Ok(all.into_iter().filter_map(|p| Some(Story { facts: facts(&p).filter(|f| f.iter().all(|f| f.0 < p.lines.len()))?, p })).collect())
    }
    fn id(&self) -> &str {
        &self.p.id
    }
    fn letters(&self) -> String {
        self.p.lines.iter().map(|l| text(&l.t)).collect()
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let mut picked: Vec<usize> = (0..self.facts.len()).collect();
        rng.shuffle(&mut picked);
        picked.truncate(ASKED);
        picked.sort_unstable();
        let mut yes: Vec<bool> = (0..picked.len()).map(|i| i % 2 == 0).collect();
        let last = yes.len() - 1;
        yes[last] = rng.below(2) == 0;
        rng.shuffle(&mut yes);
        Item { said: vec![None; picked.len()], ask: picked.into_iter().zip(yes).collect(), tale: Tale::default() }
    }
    fn fits(&self, item: &Item) -> bool {
        !item.ask.is_empty() && item.ask.len() == item.said.len() && item.ask.iter().all(|a| a.0 < self.facts.len())
    }
    fn clips(&self, _item: &Item, env: &Env) -> Option<Vec<Clip>> {
        ts_kit::tale::clips(&self.p, env)
    }
    fn opened(&self, item: &mut Item, cx: &mut Cx<Of<Self>>) {
        item.tale.update(&self.p, TaleMsg::Play, cx, tale);
        cx.focus("speaker");
    }
    fn act(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::Say(i, yes) if i < item.said.len() => {
                let first = item.said[i].is_none();
                item.said[i] = Some(yes);
                cx.sfx(Sfx::Tap);
                match item.next_open(i) {
                    Some(n) if first => cx.reveal(format!("fact-{n}")),
                    None if first => cx.focus("check"),
                    _ => {}
                }
            }
            Act::Say(..) => {}
            Act::Tale(m) => item.tale.update(&self.p, m, cx, tale),
        }
        false
    }
    fn after(&self, item: &mut Item, act: Act, cx: &mut Cx<Of<Self>>) {
        if let Act::Tale(m) = act {
            item.tale.update(&self.p, m, cx, tale);
        }
    }
    fn told(&self, item: &mut Item, cx: &mut Cx<Of<Self>>) {
        item.tale.speaker.stop(cx);
    }
    fn ready(&self, item: &Item) -> bool {
        item.said.iter().all(Option::is_some)
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let all = |of: Vec<bool>| of.into_iter().map(|y| word(y).to_lowercase()).collect::<Vec<_>>().join(" ");
        let said = all(item.said.iter().map(|s| s.unwrap_or(false)).collect());
        let right = all(item.ask.iter().map(|a| a.1).collect());
        Answer::new(item.count() == item.ask.len(), said, right).error(ErrorType::Meaning).focus("next", "facts")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let rows = (0..item.ask.len()).map(|i| self.row(item, i, vx, told.is_some()));
        div()
            .class("task")
            .class_if(told.is_some(), "results")
            .kid(h2(self.p.title_en.clone()).class("ask"))
            .kid(item.tale.player(&self.p, tale))
            .kid(div().class("facts").id("facts").kids(rows))
    }
    fn note(&self, item: &Item) -> String {
        match item.said.iter().filter(|s| s.is_none()).count() {
            0 => String::new(),
            1 => "One is still open.".into(),
            n if n == item.said.len() => String::new(),
            n => format!("{n} are still open."),
        }
    }
    fn head(&self, item: &Item, right: bool) -> String {
        if right { "All four are right".into() } else { format!("{} of {} are right", item.count(), item.ask.len()) }
    }
    fn why(&self, _item: &Item, right: bool) -> String {
        if right { String::new() } else { "Under each sentence is the line that tells you.".into() }
    }
    fn line(&self) -> Vec<Tok> {
        self.p.lines[0].t.clone()
    }
    fn meaning(&self) -> String {
        self.p.title_en.clone()
    }
}

pub type App = Rounds<Story>;

ts_kit::applet!(App);
