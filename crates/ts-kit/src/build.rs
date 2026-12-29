use crate::rounds::{Answer, Of, RoundMsg, Rounds, Task};
use crate::tiles::{Face, Tiles, TilesMsg};
use std::collections::BTreeSet;
use ts_core::prelude::*;
use ts_packs::strip;

pub const CSS: &str = concat!(include_str!("sentence.css"), include_str!("build.css"));

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Goal {
    pub show: Vec<Tok>,
    pub extra: Vec<String>,
    pub accept: Vec<String>,
}

impl Goal {
    pub fn new(show: &[Tok], accept: &[String], extra: impl IntoIterator<Item = String>) -> Goal {
        let mut left: Vec<String> = vec![];
        for w in extra {
            if !left.contains(&w) && !w.is_empty() && !show.iter().any(|t| t.w == w) {
                left.push(w);
            }
        }
        Goal { show: show.to_vec(), extra: left, accept: accept.iter().map(|a| strip(a)).collect() }
    }

    pub fn need(&self) -> usize {
        self.show.iter().filter(|t| !t.is_punct()).count()
    }

    pub fn words(&self) -> Vec<Tok> {
        self.show.iter().filter(|t| !t.is_punct()).cloned().chain(self.extra.iter().map(|w| Tok::new(w.as_str()))).collect()
    }

    pub fn closing(&self) -> &str {
        self.show.last().filter(|t| t.is_punct()).map_or("", |t| t.w.as_str())
    }

    pub fn said(&self, laid: &[usize]) -> Vec<Tok> {
        let words = self.words();
        laid.iter().filter_map(|i| words.get(*i).cloned()).chain(self.show.last().filter(|t| t.is_punct()).cloned()).collect()
    }

    pub fn takes(&self, laid: &[usize]) -> bool {
        let said = ts_packs::bare(&self.said(laid));
        said == ts_packs::bare(&self.show) || self.accept.contains(&said)
    }

    pub fn is_shown(&self, laid: &[usize]) -> bool {
        ts_packs::bare(&self.said(laid)) == ts_packs::bare(&self.show)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Built {
    pub mix: Vec<usize>,
    pub tiles: Tiles,
    pub laid: Vec<usize>,
}

impl Built {
    pub fn new(goal: &Goal, rng: &mut Rng) -> Built {
        let mut mix: Vec<usize> = (0..goal.words().len()).collect();
        for _ in 0..20 {
            rng.shuffle(&mut mix);
            if !goal.takes(&mix.iter().copied().filter(|i| *i < goal.need()).collect::<Vec<_>>()) {
                break;
            }
        }
        Built { tiles: Tiles::bank((0..mix.len()).collect()), mix, laid: vec![] }
    }

    pub fn row(&self) -> Vec<usize> {
        self.tiles.row.iter().filter_map(|tile| self.mix.get(*tile).copied()).collect()
    }

    pub fn fits(&self, goal: &Goal) -> bool {
        let n = goal.words().len();
        let each_once = |v: &[usize]| v.iter().all(|i| *i < n) && v.iter().collect::<BTreeSet<_>>().len() == v.len();
        [&self.mix, &self.tiles.bank].iter().all(|v| v.len() == n && each_once(v)) && each_once(&self.tiles.row) && each_once(&self.laid)
    }

    pub fn update<M: 'static>(&mut self, goal: &Goal, m: TilesMsg, cx: &mut Cx<M>) {
        let had = self.tiles.row.len();
        self.tiles.update(m, cx);
        if had < goal.need() && self.tiles.row.len() == goal.need() {
            cx.focus("check");
        }
    }

    pub fn check(&mut self, goal: &Goal) -> Answer {
        self.laid = self.row();
        let right = goal.takes(&self.laid);
        if !right {
            let tile = |word: usize| self.mix.iter().position(|m| *m == word);
            self.tiles.row = (0..goal.need()).filter_map(tile).collect();
        }
        let words = |laid: &[usize]| {
            let mut w: Vec<String> = goal.said(laid).into_iter().map(|t| t.w).collect();
            w.sort();
            w
        };
        let same = words(&self.laid) == words(&(0..goal.need()).collect::<Vec<_>>());
        Answer::new(right, ts_packs::text(&goal.said(&self.laid)), ts_packs::text(&goal.show))
            .error(if same { ErrorType::Order } else { ErrorType::Form })
            .focus("row", "yours")
    }

    pub fn board<M: Clone + 'static>(
        &self,
        vx: &Vx,
        goal: &Goal,
        told: Option<bool>,
        meaning: &str,
        wrap: impl Fn(TilesMsg) -> M + Clone + 'static,
    ) -> Node<M> {
        let words = goal.words();
        let wrong = told == Some(false);
        let laid = |w: &str| self.laid.iter().any(|i| words[*i].w == w);
        let face = |tile: usize| {
            let t = &words[self.mix[tile]];
            Face::word(vx, t).mark((wrong && !laid(&t.w)).then_some(true))
        };
        let mut row =
            self.tiles.row_view(told.is_none(), "Press a word or drag it here", face, wrap.clone()).class_if(told.is_some(), "told");
        if wrong {
            row = row.aria("The right sentence");
        }
        let mark = goal.closing().to_string();
        let row = row.kid(when(!mark.is_empty(), || span().class("closing").zh().key("closing").attr("data-tile", "closing").text(mark)));
        let line = |label: &'static str, t: &[Tok]| {
            div().class("said").kid(span().class("muted").text(label)).kid(zh::line(t).view(vx).class("small"))
        };
        let below = match told {
            None => self.tiles.bank_view(true, face, wrap),
            Some(right) => div()
                .class("lines")
                .kid(p(meaning.to_string()).class("means"))
                .kid(when(!right, || line("Your answer:", &goal.said(&self.laid)).id("yours")))
                .kid(when(right && !goal.is_shown(&self.laid), || line("Also right:", &goal.show))),
        };
        div().class("board").attr("data-fly", "").kid(row).kid(below)
    }
}

pub trait Build: Clone + 'static {
    const META: Meta;
    const CSS: &'static str = self::CSS;
    const LEAD: &'static str;
    const SIGN: &'static str;
    const SKILL: Skill = Skill::Grammar;

    fn load(env: &Env) -> Result<Vec<Self>, Fault>;
    fn id(&self) -> &str;
    fn goal(&self) -> Goal;
    fn kind(&self) -> usize {
        0
    }
    fn letters(&self) -> String {
        String::new()
    }
    fn ask<M: Clone + 'static>(&self, vx: &Vx) -> Node<M>;
    fn why(&self, said: &str, right: bool) -> String;
    fn meaning(&self) -> String;
    fn after<M: Clone + 'static>(&self, _vx: &Vx) -> Node<M> {
        empty()
    }
}

#[derive(Clone, Debug)]
pub struct Making<T>(pub T);

pub type Builder<T> = Rounds<Making<T>>;

impl<T: Build> Task for Making<T> {
    type Item = Built;
    type Act = TilesMsg;
    const META: Meta = T::META;
    const CSS: &'static str = T::CSS;
    const LEAD: &'static str = T::LEAD;
    const SIGN: &'static str = T::SIGN;
    const SKILL: Skill = T::SKILL;

    fn load(env: &Env) -> Result<Vec<Self>, Fault> {
        Ok(T::load(env)?.into_iter().map(Making).collect())
    }
    fn id(&self) -> &str {
        self.0.id()
    }
    fn kind(&self) -> usize {
        self.0.kind()
    }
    fn letters(&self) -> String {
        let goal = self.0.goal();
        format!("{}{}{}", self.0.letters(), ts_packs::text(&goal.show), goal.extra.concat())
    }
    fn fresh(&self, rng: &mut Rng) -> Built {
        Built::new(&self.0.goal(), rng)
    }
    fn fits(&self, item: &Built) -> bool {
        item.fits(&self.0.goal())
    }
    fn act(&self, item: &mut Built, act: TilesMsg, cx: &mut Cx<Of<Self>>) -> bool {
        item.update(&self.0.goal(), act, cx);
        false
    }
    fn ready(&self, item: &Built) -> bool {
        !item.tiles.row.is_empty()
    }
    fn judge(&self, item: &mut Built) -> Answer {
        item.check(&self.0.goal())
    }
    fn ask(&self, item: &Built, vx: &Vx, told: Option<bool>) -> Node<Of<Self>> {
        div()
            .class("part")
            .kid(self.0.ask(vx))
            .kid(item.board(vx, &self.0.goal(), told, &self.0.meaning(), RoundMsg::Do))
            .kid(when(told.is_some(), || self.0.after(vx)))
    }
    fn head(&self, _item: &Built, right: bool) -> String {
        if right { "Right" } else { "Compare the two" }.into()
    }
    fn why(&self, item: &Built, right: bool) -> String {
        self.0.why(&ts_packs::bare(&self.0.goal().said(&item.laid)), right)
    }
    fn line(&self) -> Vec<Tok> {
        self.0.goal().show
    }
    fn meaning(&self) -> String {
        self.0.meaning()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub mod play {
    use super::*;
    use ts_core::host::TestHost;

    pub fn lay<T: Build>(h: &mut TestHost<Builder<T>>, words: &[usize]) {
        for w in words {
            let tile = h.app().now().0.mix.iter().position(|m| m == w).expect("the word is on the board");
            h.click_id(&format!("tile-{tile}"));
        }
    }
    pub fn shown<T: Build>(h: &TestHost<Builder<T>>) -> Vec<usize> {
        (0..h.app().now().1.0.goal().need()).collect()
    }
    pub fn answer<T: Build>(h: &mut TestHost<Builder<T>>, right: bool) {
        let mut row = shown(h);
        if !right {
            row.pop();
        }
        lay(h, &row);
        h.click_id("check");
    }
    pub fn round<T: Build>(h: &mut TestHost<Builder<T>>) {
        h.click("Start");
        for n in 0..h.app().run.ids.len() {
            match n {
                1 => answer(h, false),
                2 => {
                    for word in shown(h).iter().rev() {
                        let tile = h.app().now().0.mix.iter().position(|m| m == word).unwrap();
                        h.drag(&tile.to_string(), "row", 0);
                        h.wait(400.0);
                    }
                    h.click("Check");
                }
                3 => {
                    lay(h, &[1]);
                    h.key("Backspace");
                    let extra = h.app().now().1.0.goal().words().len() - 1;
                    lay(h, &[extra, 0]);
                    h.click("Check");
                }
                _ => answer(h, true),
            }
            h.click_id("next");
        }
        h.click("Practice only these 2");
        while h.state() != "done" {
            answer(h, true);
            h.click_id("next");
        }
    }
    pub fn every<T: Build>() {
        for t in &TestHost::<Builder<T>>::new().app().all {
            let goal = t.0.goal();
            let right: Vec<usize> = (0..goal.need()).collect();
            assert!(goal.takes(&right) && goal.words().len() > goal.need(), "{}", t.id());
            assert!(!goal.takes(&right[1..]) || goal.accept.contains(&ts_packs::bare(&goal.said(&right[1..]))), "{}", t.id());
            assert!(!t.0.why("", true).is_empty(), "{}", t.id());
        }
    }
}
