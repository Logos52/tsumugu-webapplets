use ts_kit::packs::{GrammarPack, TimelineItem, text};
use ts_kit::prelude::*;

const MARKERS: [&str; 5] = ["了", "過", "在", "著", "要…了"];
const WHEN: [&str; 3] = ["Before now", "Now", "Soon"];

#[derive(Clone, Debug)]
pub struct Event(pub TimelineItem);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub when: Option<usize>,
    pub marker: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub enum Act {
    When(usize),
    Marker(usize),
}

impl Event {
    pub fn when(&self) -> usize {
        self.0.when as usize
    }
    pub fn marker(&self) -> usize {
        MARKERS.iter().position(|m| *m == self.0.marker).unwrap_or(0)
    }
    fn plain(&self) -> Vec<Tok> {
        self.0.t.iter().enumerate().filter(|(i, _)| !self.0.blank.contains(i)).map(|(_, t)| t.clone()).collect()
    }
    fn time(&self, item: &Said, told: bool) -> Node<Of<Self>> {
        div().class("time").role("group").aria("When does it happen?").kids(WHEN.into_iter().enumerate().map(|(i, name)| {
            let (on, right) = (item.when == Some(i), told && i == self.when());
            button()
                .class("stop")
                .class_if(on && !told, "on")
                .class_if(right, "right")
                .class_if(told && on && !right, "wrong")
                .id(format!("when-{i}"))
                .pressed(on)
                .disabled(told)
                .on_click(RoundMsg::Do(Act::When(i)))
                .kid(span().class("dot").kid(when(right, || icon("check"))))
                .kid(span().text(name))
                .kid(when(told && (on || right), || span().class("sr").text(if right { "Right answer" } else { "Your answer" })))
        }))
    }
}

impl Task for Event {
    type Item = Said;
    type Act = Act;
    const META: Meta = Meta {
        no: 65,
        slug: "aspect-timeline",
        title: "When does it happen?",
        how: "Read what is going on. Press the time on the line, then the small word that shows it in Chinese, and press Check.",
        packs: &["grammar"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/rounds.css"), include_str!("style.css"));
    const LEAD: &'static str =
        "Chinese verbs have no tenses. Small words show if something is done, going on, or about to start. Pick the time and the word.";
    const SIGN: &'static str = "clock";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let mut all = env.pack::<GrammarPack>("grammar")?.timeline;
        all.retain(|t| MARKERS.contains(&t.marker.as_str()) && !t.blank.is_empty());
        Ok(all.into_iter().map(Event).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn kind(&self) -> usize {
        self.marker()
    }
    fn letters(&self) -> String {
        format!("{}{}{}", text(&self.0.t), self.0.why, MARKERS.concat())
    }
    fn fresh(&self, _rng: &mut Rng) -> Said {
        Said::default()
    }
    fn fits(&self, item: &Said) -> bool {
        item.when.is_none_or(|i| i < WHEN.len()) && item.marker.is_none_or(|i| i < MARKERS.len())
    }
    fn act(&self, item: &mut Said, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        match act {
            Act::When(i) => item.when = Some(i),
            Act::Marker(i) => item.marker = Some(i),
        }
        cx.sfx(Sfx::Tap);
        if self.ready(item) {
            cx.focus("check");
        }
        false
    }
    fn ready(&self, item: &Said) -> bool {
        item.when.is_some() && item.marker.is_some()
    }
    fn judge(&self, item: &mut Said) -> Answer {
        let (time, form) = (item.when == Some(self.when()), item.marker == Some(self.marker()));
        let say = |when: usize, marker: usize| format!("{} {}", WHEN[when], MARKERS[marker]);
        Answer::new(time && form, say(item.when.unwrap_or(0), item.marker.unwrap_or(0)), say(self.when(), self.marker()))
            .error(if form { ErrorType::Meaning } else { ErrorType::Form })
            .word(&self.0.marker)
            .focus("whole", "whole")
    }

    fn ask(&self, item: &Said, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        let mut list = options("Which word shows it?", |i| RoundMsg::Do(Act::Marker(i))).cols(5).chosen(item.marker);
        for m in MARKERS {
            let mut face = span().class("marker");
            for (k, w) in m.split('…').enumerate() {
                let gap = when(k > 0, || span().class("gap").hidden_from_readers().text("…"));
                face = face.kid(gap).kid(zh::chars(w, &zh::syl(vx.env, w), vx.ruby).zh());
            }
            list = list.add(m, face);
        }
        if told.is_some() {
            list = list.reveal(&[self.marker()]);
        }
        let hit = |k: usize| if self.0.blank.contains(&k) { "hit" } else { "" };
        let line = match told {
            None => zh::line(&self.plain()).view(vx).id("plain"),
            Some(_) => zh::line(&self.0.t).mark(&hit).view(vx).id("whole"),
        };
        div()
            .class("task")
            .kid(when(told.is_none(), || h2("Pick the time, then the word that shows it").class("ask")))
            .kid(p(self.0.scene.clone()).class("happens"))
            .kid(self.time(item, told.is_some()))
            .kid(div().class("model").kid(line).kid(when(told.is_some(), || p(self.0.en.clone()).class("means"))))
            .kid(list.view())
    }
    fn note(&self, item: &Said) -> String {
        match (item.when, item.marker) {
            (None, None) => "",
            (Some(_), None) => "Now the word that shows it.",
            (None, Some(_)) => "Now the time on the line.",
            _ => "",
        }
        .into()
    }
    fn head(&self, item: &Said, _right: bool) -> String {
        match (item.when == Some(self.when()), item.marker == Some(self.marker())) {
            (true, true) => "Right",
            (true, false) => "Right time, another word",
            (false, true) => "Right word, another time",
            _ => "Not quite",
        }
        .into()
    }
    fn why(&self, _item: &Said, _right: bool) -> String {
        self.0.why.clone()
    }
    fn line(&self) -> Vec<Tok> {
        self.0.t.clone()
    }
    fn meaning(&self) -> String {
        self.0.en.clone()
    }
}

pub type App = Rounds<Event>;

ts_kit::applet!(App);
