use ts_kit::packs::{Combine, GrammarPack, bare, text};
use ts_kit::prelude::*;

#[derive(Clone, Debug)]
pub struct Join(pub Combine);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Put {
    pub at: [Option<(usize, usize)>; 2],
    pub now: usize,
}

#[derive(Clone, Copy, Debug)]
pub enum Act {
    Pick(usize),
    Place(usize, usize),
    Drop(usize, usize, usize),
}

fn words(t: &[Tok]) -> Vec<Tok> {
    t.iter().filter(|t| !t.is_punct()).cloned().collect()
}

impl Join {
    fn half(&self, line: usize) -> Vec<Tok> {
        words(if line == 0 { &self.0.a } else { &self.0.b })
    }
    fn connector(&self, i: usize) -> Tok {
        Tok { r: Some(Role::Connector), ..Tok::new(self.0.pair[i].as_str()) }
    }

    fn written(&self, item: &Put, without: usize) -> Vec<Tok> {
        let mut out = vec![];
        for line in 0..2 {
            let mut half: Vec<(Option<usize>, Tok)> = self.half(line).into_iter().map(|t| (None, t)).collect();
            let mut put: Vec<(usize, usize)> = (0..2).filter_map(|i| item.at[i].filter(|p| p.0 == line).map(|p| (p.1, i))).collect();
            put.sort_unstable();
            for (at, i) in put.into_iter().rev() {
                half.insert(at.min(half.len()), (Some(i), self.connector(i)));
            }
            let mut skip = if line == 1 { without } else { 0 };
            half.retain(|(mine, _)| {
                let drop = mine.is_none() && skip > 0;
                skip -= usize::from(drop);
                !drop
            });
            out.extend(half.into_iter().map(|(_, t)| t));
            if line == 0 && !(without > 0 && self.0.pair[0] == "一") {
                out.push(Tok::new("，"));
            }
        }
        out.push(Tok::new("。"));
        out
    }
    fn repeated(&self) -> usize {
        let (a, b) = (self.half(0), self.half(1));
        let same = a.iter().zip(&b).take_while(|(a, b)| a.w == b.w).count();
        if same == 0 && b.first().is_some_and(|t| matches!(t.w.as_str(), "他" | "她")) { 1 } else { same }
    }
    pub fn said(&self, item: &Put) -> Option<Vec<Tok>> {
        let mut tries: Vec<Vec<Tok>> = (0..=self.repeated()).rev().map(|n| self.written(item, n)).collect();
        tries.sort_by_cached_key(|t| bare(t) != bare(&self.0.show));
        tries.into_iter().find(|t| bare(t) == bare(&self.0.show) || self.0.accept.contains(&bare(t)))
    }
    fn marked(&self, vx: &Vx, t: &[Tok]) -> Node<Of<Self>> {
        let mark = |k: usize| if self.0.pair.contains(&t[k].w) && t[k].r == Some(Role::Connector) { "hit" } else { "" };
        zh::line(t).mark(&mark).view(vx).id("joined")
    }
    fn usual(&self) -> Vec<Tok> {
        let mark = |t: &Tok| if self.0.pair.contains(&t.w) { Tok { r: Some(Role::Connector), ..t.clone() } } else { t.clone() };
        self.0.show.iter().map(mark).collect()
    }
}

impl Task for Join {
    type Item = Put;
    type Act = Act;
    const META: Meta = Meta {
        no: 64,
        slug: "combine-sentences",
        title: "Join two sentences",
        how: "Two connecting words make one sentence of two. Press a connecting word, then the place where it goes, or drag it there. If both sentences have the same subject, you don't need to say it twice.",
        packs: &["grammar"],
        states: &["idle", "answering", "checked", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = concat!(
        include_str!("../../../crates/ts-kit/src/rounds.css"),
        include_str!("../../../crates/ts-kit/src/places.css"),
        include_str!("style.css")
    );
    const LEAD: &'static str = "Two connecting words, such as because and so, make one sentence of two. Put each one where it goes.";
    const SIGN: &'static str = "link";

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        let mut all = env.pack::<GrammarPack>("grammar")?.combines;
        all.retain(|c| c.pair.len() == 2);
        Ok(all.into_iter().map(Join).collect())
    }
    fn id(&self) -> &str {
        &self.0.id
    }
    fn kind(&self) -> usize {
        ["因為", "雖然", "一", "不但", "如果"].iter().position(|w| *w == self.0.pair[0]).unwrap_or(5)
    }
    fn letters(&self) -> String {
        let c = &self.0;
        format!("{}{}{}{}{}，。", text(&c.a), text(&c.b), text(&c.show), c.pair.concat(), c.why)
    }
    fn fresh(&self, _rng: &mut Rng) -> Put {
        Put::default()
    }
    fn fits(&self, item: &Put) -> bool {
        item.now < 2 && item.at.iter().flatten().all(|(line, at)| *line < 2 && *at <= self.half(*line).len())
    }
    fn act(&self, item: &mut Put, act: Act, cx: &mut Cx<Of<Self>>) -> bool {
        let (i, to) = match act {
            Act::Pick(i) => {
                item.now = i.min(1);
                cx.sfx(Sfx::Tap);
                return false;
            }
            Act::Place(line, at) => (item.now, (line, at)),
            Act::Drop(i, line, at) => (i.min(1), (line, at)),
        };
        if to.0 > 1 || to.1 > self.half(to.0).len() {
            return false;
        }
        if item.at[1 - i] == Some(to) {
            item.at[1 - i] = None;
        }
        item.at[i] = Some(to);
        item.now = if item.at[1 - i].is_none() { 1 - i } else { i };
        cx.sfx(Sfx::Drop);
        if self.ready(item) {
            cx.focus("check");
        }
        false
    }
    fn ready(&self, item: &Put) -> bool {
        item.at.iter().all(Option::is_some)
    }
    fn judge(&self, item: &mut Put) -> Answer {
        let said = self.said(item);
        let crossed = item.at.iter().enumerate().any(|(i, at)| at.is_some_and(|(line, _)| line != i));
        let chosen = text(said.as_ref().unwrap_or(&self.written(item, 0)));
        let a = Answer::new(said.is_some(), chosen, text(&self.0.show));
        a.error(if crossed { ErrorType::Form } else { ErrorType::Order }).word(&self.0.pair[0]).focus("joined", "yours")
    }

    fn ask(&self, item: &Put, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        if let Some(right) = told {
            let said = self.said(item).unwrap_or_else(|| self.usual());
            let yours = self.written(item, 0);
            let usual = self.usual();
            let other = right && bare(&said) != bare(&usual);
            return div()
                .class("task")
                .kid(h2(if right { "One sentence" } else { "The right sentence" }).class("ask"))
                .kid(div().class("sentence").kid(self.marked(vx, &said)))
                .kid(p(self.0.show_en.clone()).class("means"))
                .kid(
                    div()
                        .class("lines")
                        .kid(when(!right, || said_line(vx, "Your sentence:", &yours).id("yours")))
                        .kid(when(other, || said_line(vx, "Also right:", &usual))),
                );
        }
        let mut list = options("The connecting words", |i| RoundMsg::Do(Act::Pick(i))).chosen(Some(item.now));
        for i in 0..2 {
            let t = self.connector(i);
            list = list.word(&t.w, &vx.env.lex.syllables(&t), vx.ruby);
        }
        let list = match list.view() {
            Node::El(mut e) => {
                e.kids =
                    e.kids.into_iter().enumerate().map(|(i, k)| k.class_if(item.at[i].is_some(), "used").drag(i.to_string())).collect();
                Node::El(e)
            }
            n => n,
        };
        let of = [self.connector(0), self.connector(1)];
        let half = |line: usize, name: &'static str, toks: &[Tok], en: &str| {
            let mut row = places(toks).first().named(name).lit(!self.ready(item));
            for (at, t) in item.at.iter().zip(&of) {
                row = row.held(at.filter(|p| p.0 == line).map(|p| p.1), Some(t));
            }
            let row = row.view(
                vx,
                move |at| RoundMsg::Do(Act::Place(line, at)),
                move |w, at| w.parse().ok().filter(|i| *i < 2).map(|i| RoundMsg::Do(Act::Drop(i, line, at))),
            );
            div().class("half").kid(div().class("sentence").kid(row)).kid(p(en.to_string()).class("muted"))
        };
        div()
            .class("task")
            .kid(h2("Make one sentence").class("ask"))
            .kid(p(self.0.pair_en.clone()).class("meaning"))
            .kid(list)
            .kid(half(0, "a", &self.0.a, &self.0.a_en))
            .kid(half(1, "b", &self.0.b, &self.0.b_en))
    }
    fn note(&self, item: &Put) -> String {
        match item.at.iter().filter(|a| a.is_some()).count() {
            0 => "Press the place where the marked word goes.".into(),
            1 => "Now the other one.".into(),
            _ => String::new(),
        }
    }
    fn why(&self, _item: &Put, _right: bool) -> String {
        self.0.why.clone()
    }
    fn line(&self) -> Vec<Tok> {
        self.0.show.clone()
    }
    fn meaning(&self) -> String {
        self.0.show_en.clone()
    }
}

fn said_line<M>(vx: &Vx, label: &'static str, t: &[Tok]) -> Node<M> {
    said(vx, label, zh::line(t))
}

pub type App = Rounds<Join>;

ts_kit::applet!(App);
