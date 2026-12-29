use ts_kit::packs::{Passage, SentencePack, text};
use ts_kit::prelude::*;

type Event = (usize, &'static str);

const EVENTS: [(&str, &[Event]); 9] = [
    ("p01", &[(0, "Gets up late"), (1, "Leaves without breakfast"), (2, "Thinks of the umbrella"), (3, "Gets wet in the rain")]),
    ("p02", &[(0, "Goes to the night market"), (1, "Has noodles and juice"), (2, "The sister buys a jacket"), (3, "Their feet hurt")]),
    ("p03", &[(0, "Takes the bus every day"), (1, "Gets a bicycle"), (2, "Practices for three days"), (3, "Rides to school")]),
    (
        "p04",
        &[
            (0, "The cat is gone"),
            (1, "They look in the park"),
            (2, "There is a sound at the door"),
            (3, "The cat walks in"),
            (4, "The cat falls asleep"),
        ],
    ),
    (
        "p05",
        &[
            (1, "Cleans the living room"),
            (2, "Puts the books back"),
            (2, "Takes out the trash"),
            (3, "Dad puts food on the table"),
            (3, "The guests are here"),
        ],
    ),
    ("p06", &[(1, "Moves the desk"), (2, "Puts magazines in a box"), (3, "The brother helps carry"), (4, "The room looks bigger")]),
    (
        "p07",
        &[(1, "The umbrella is taken"), (2, "A classmate borrows the pen"), (2, "The pen does not come back"), (3, "The clothes get wet")],
    ),
    (
        "p08",
        &[
            (0, "The cake is gone"),
            (1, "The brother says it was not him"),
            (2, "The sister says it was not her"),
            (3, "They look at the dog’s nose"),
        ],
    ),
    (
        "p09",
        &[
            (0, "Leaves home"),
            (1, "Walks to the metro station"),
            (1, "Rides four stops"),
            (2, "Walks for five minutes"),
            (3, "Is at school"),
        ],
    ),
];

#[derive(Clone, Debug)]
pub struct Story {
    pub p: Passage,
    pub events: &'static [Event],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub tiles: Tiles,
    pub first: Vec<usize>,
    #[serde(skip)]
    pub tale: Tale,
}

#[derive(Clone, Debug)]
pub enum Act {
    Tiles(TilesMsg),
    Tale(TaleMsg),
}

fn tale(m: TaleMsg) -> RoundMsg<Act> {
    RoundMsg::Do(Act::Tale(m))
}

impl Story {
    fn right(&self) -> Vec<usize> {
        (0..self.events.len()).collect()
    }
    fn count(&self, item: &Item) -> usize {
        order::kept(&item.tiles.row, &self.right()).into_iter().filter(|k| *k).count()
    }
    fn names(&self, of: &[usize]) -> String {
        of.iter().map(|i| self.events[*i].1).collect::<Vec<_>>().join(" / ")
    }
    fn told_row(&self, item: &Item, i: usize, kept: &[bool], vx: &Vx) -> Node<Of<Self>> {
        let (line, name) = self.events[i];
        let was = item.tiles.row.iter().position(|x| *x == i).unwrap_or(i);
        let hit = kept[was];
        let shared = i > 0 && self.events[i - 1].0 == line;
        div()
            .class("event")
            .class(if hit { "kept" } else { "moved" })
            .id(format!("event-{i}"))
            .kid(
                div().class("top").kid(span().class("at").text((i + 1).to_string())).kid(span().class("name").text(name)).kid(
                    span()
                        .class("was")
                        .kid(when(hit, || icon("check")))
                        .kid(when(!hit, || span().text(format!("You put it {}", order::nth(was))))),
                ),
            )
            .kid(when(!shared, || {
                div().class("proof").kid(item.tale.hear(line, tale)).kid(
                    div().kid(zh::line(&self.p.lines[line].t).view(vx).class("small")).kid(p(self.p.lines[line].en.clone()).class("muted")),
                )
            }))
    }
}

impl Task for Story {
    type Item = Item;
    type Act = Act;
    const META: Meta = Meta {
        no: 31,
        slug: "listen-and-sequence",
        title: "What happened first?",
        how: "Listen to a short story and drag its events into the order in which you hear them. With the keyboard, use the arrow keys on an event to move it.",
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
    const LEAD: &'static str = "Listen to a short story and put its events in order.";
    const SIGN: &'static str = "order";
    const SKILL: Skill = Skill::Listen;
    const ROUND: usize = 3;
    const HEARD: bool = true;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let events = |p: &Passage| EVENTS.iter().find(|e| e.0 == p.id).map(|e| e.1);
        let all = env.pack::<SentencePack>("sentences")?.passages;
        Ok(all
            .into_iter()
            .filter_map(|p| Some(Story { events: events(&p).filter(|e| e.iter().all(|e| e.0 < p.lines.len()))?, p }))
            .collect())
    }
    fn id(&self) -> &str {
        &self.p.id
    }
    fn letters(&self) -> String {
        self.p.lines.iter().map(|l| text(&l.t)).collect()
    }
    fn fresh(&self, rng: &mut Rng) -> Item {
        let right = self.right();
        let mut row = right.clone();
        while order::kept(&row, &right).into_iter().filter(|k| *k).count() > right.len() / 2 {
            rng.shuffle(&mut row);
        }
        Item { first: row.clone(), tiles: Tiles::list(row), tale: Tale::default() }
    }
    fn fits(&self, item: &Item) -> bool {
        let all = |of: &[usize]| {
            let mut of = of.to_vec();
            of.sort_unstable();
            of == self.right()
        };
        item.tiles.bank.is_empty() && all(&item.tiles.row) && all(&item.first)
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
            Act::Tiles(m) => item.tiles.update(m, cx),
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
        item.tiles.row != item.first
    }
    fn judge(&self, item: &mut Item) -> Answer {
        let right = self.right();
        Answer::new(item.tiles.row == right, self.names(&item.tiles.row), self.names(&right))
            .error(ErrorType::Order)
            .focus("next", "events")
    }

    fn ask(&self, item: &Item, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let task = div()
            .class("task")
            .kid(h2(if told.is_some() { self.p.title_en.clone() } else { "Put the events in order".into() }).class("ask"));
        let task = task.kid(item.tale.player(&self.p, tale));
        if told.is_some() {
            let kept = order::kept(&item.tiles.row, &self.right());
            return task
                .class("results")
                .kid(div().class("events").id("events").kids((0..self.events.len()).map(|i| self.told_row(item, i, &kept, vx))));
        }
        let face = |i: usize| {
            let name = self.events[i].1;
            Face { name: name.into(), node: span().class("name").text(name), role: None, mark: None }
        };
        let task = task.kid(p("Drag an event, or tap it, then its new place.").class("muted hint"));
        task.kid(item.tiles.list_view(true, face, |m| RoundMsg::Do(Act::Tiles(m))))
    }
    fn head(&self, item: &Item, right: bool) -> String {
        match self.events.len() - self.count(item) {
            _ if right => "Right".into(),
            1 => "One event was out of place".into(),
            n => format!("{n} events were out of place"),
        }
    }
    fn why(&self, _item: &Item, right: bool) -> String {
        if right { String::new() } else { "This is the order of the story. Play a line to hear it again.".into() }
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
