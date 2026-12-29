pub mod grid;

use grid::*;
use ts_kit::prelude::*;

const CELL: f32 = 100.0;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    words: Vec<String>,
    grid: Grid,
    found: Vec<usize>,
    shown: Vec<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
    pub from: usize,
    pub to: usize,
}

pub struct App {
    pub run: Run,
    pub words: Vec<Word>,
    pub grid: Grid,
    next: (Vec<Word>, Grid),
    pub found: Vec<usize>,
    pub shown: Vec<usize>,
    pub reach: Option<Reach>,
    down: bool,
    tapped: bool,
    pub cursor: Option<usize>,
    pub miss: Vec<usize>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Start,
    Down([f32; 2]),
    Move([f32; 2]),
    Up,
    Drop,
    Focus(bool),
    Go(isize, isize),
    Mark,
    Show,
    Next,
}

fn cell(p: [f32; 2]) -> usize {
    let at = |x: f32| ((x / CELL).max(0.0) as usize).min(SIDE - 1);
    at(p[1]) * SIDE + at(p[0])
}

fn place(i: usize) -> String {
    format!("row {}, column {}", i / SIDE + 1, i % SIDE + 1)
}

impl App {
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let mut words = vec![];
        for w in pick::ranked(&mut cx.rng, &cx.store, env.meta.slug, &env.words, fits) {
            let new = |o: &Word| o.w != w.w && o.en != w.en && !o.w.contains(&w.w) && !w.w.contains(&o.w);
            if words.len() < WORDS && words.iter().all(new) {
                words.push(w);
            }
        }
        cx.rng.shuffle(&mut words);
        let fill: Vec<char> = env.words.iter().chain(env.everyday()).filter(|w| fits(w)).flat_map(|w| w.w.chars()).collect();
        let grid = if words.is_empty() { None } else { Grid::lay(&mut cx.rng, &words, &fill) };
        cx.letters(grid.iter().flat_map(|g| &g.cells).collect::<String>());
        self.next = grid.map_or_else(Default::default, |g| (words, g));
    }
    fn begin(&mut self, cx: &mut Cx<Msg>) {
        (self.words, self.grid) = std::mem::take(&mut self.next);
        self.run = Run::start(self.words.iter().map(|w| w.id.clone()).collect(), cx.now);
        (self.found, self.shown) = (vec![], vec![]);
        self.clear();
    }
    fn clear(&mut self) {
        (self.reach, self.down, self.tapped) = (None, false, false);
        self.miss.clear();
    }
    pub fn open(&self, i: usize) -> bool {
        !self.found.contains(&i) && !self.shown.contains(&i)
    }
    fn read(&mut self, cx: &mut Cx<Msg>) {
        let Some(r) = self.reach.take() else { return };
        self.tapped = false;
        let path = line(r.from, r.to);
        let text = self.grid.text(&path);
        let back: String = text.chars().rev().collect();
        match (0..self.words.len()).find(|i| self.open(*i) && [&text, &back].contains(&&self.words[*i].w)) {
            Some(i) => {
                self.grid.places[i] = if self.words[i].w == text { path } else { path.into_iter().rev().collect() };
                self.found.push(i);
                self.close(i, true, cx);
            }
            None => {
                self.miss = path;
                cx.sfx(Sfx::Wrong);
                cx.announce(format!("{text} is not one of the words"));
            }
        }
    }
    fn close(&mut self, i: usize, right: bool, cx: &mut Cx<Msg>) {
        let w = &self.words[i];
        let place = self.run.marks.len();
        if let Some(now) = self.run.ids.iter().position(|id| *id == w.id) {
            self.run.ids.swap(place, now);
        }
        let mark = if right { Mark::Right } else { Mark::Skip };
        let ms = self.run.judge(cx, mark, &format!("clue-{i}"));
        cx.result(Scored::new(&w.id).right(right).hints(u32::from(!right)).ms(ms).word(&w.w).skill(Skill::Recall));
        cx.announce(format!("{}, {}", w.w, w.en));
        if self.found.len() + self.shown.len() == self.words.len() {
            cx.focus("next");
        } else {
            self.run.advance(cx.now);
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 27,
        slug: "word-search",
        title: "Word search",
        how: "Read a meaning, think of the word, and find it in the grid. Words go across or down. Slide from the first character to the last, or press the first and then the last.",
        packs: &["book1"],
        states: &["idle", "searching", "told", "done", "error"],
        keys: &[],
        note: "On a keyboard, move with the arrow keys and press Enter on the first and the last character.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut app = App {
            run: Run::default(),
            words: vec![],
            grid: Grid::default(),
            next: Default::default(),
            found: vec![],
            shown: vec![],
            reach: None,
            down: false,
            tapped: false,
            cursor: None,
            miss: vec![],
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            let words: Vec<Word> = s.words.iter().filter_map(|id| cx.env.words.iter().find(|w| w.id == *id).cloned()).collect();
            let closed: BTreeSet<usize> = s.found.iter().chain(&s.shown).copied().collect();
            let whole = words.len() == s.words.len()
                && words.len() == s.run.ids.len()
                && s.grid.is_whole(&words)
                && closed.len() == s.run.marks.len()
                && closed.iter().all(|i| *i < words.len());
            if whole && !words.is_empty() {
                (app.run, app.words, app.grid, app.found, app.shown) = (s.run, words, s.grid, s.found, s.shown);
                app.run.resume(cx.now);
                cx.letters(app.grid.cells.iter().collect::<String>());
            }
        }
        if matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::From(n) => cx.words_from(n),
            Msg::Start => {
                if self.next.0.is_empty() {
                    self.prepare(cx);
                }
                if !self.next.0.is_empty() {
                    self.begin(cx);
                }
            }
            Msg::Next => {
                self.clear();
                self.cursor = None;
                if self.run.next(cx, json!({ "lesson": cx.env.from })) {
                    self.prepare(cx);
                }
            }
            _ if self.run.stage != Stage::Ask => {}
            Msg::Down(p) => {
                let at = cell(p);
                self.miss.clear();
                self.cursor = None;
                self.down = true;
                match (&mut self.reach, self.tapped) {
                    (Some(r), true) => r.to = at,
                    _ => {
                        self.reach = Some(Reach { from: at, to: at });
                        cx.sfx(Sfx::Pick);
                    }
                }
            }
            Msg::Move(p) => {
                let at = cell(p);
                if let Some(r) = self.reach.as_mut().filter(|r| self.down && r.to != at) {
                    r.to = at;
                }
            }
            Msg::Up => {
                if !std::mem::take(&mut self.down) {
                    return;
                }
                match (self.reach, self.tapped) {
                    (Some(r), true) if r.from == r.to => self.clear(),
                    (Some(r), false) if r.from == r.to => self.tapped = true,
                    _ => self.read(cx),
                }
            }
            Msg::Drop => self.clear(),
            Msg::Focus(on) => {
                if !on {
                    self.cursor = None;
                } else if !self.down && self.cursor.is_none() {
                    self.cursor = Some(self.reach.map_or(0, |r| r.to));
                }
            }
            Msg::Go(down, right) => {
                self.miss.clear();
                let at = self.cursor.unwrap_or(0);
                let step = |x: usize, d: isize| x.saturating_add_signed(d).min(SIDE - 1);
                let to = step(at / SIDE, down) * SIDE + step(at % SIDE, right);
                self.cursor = Some(to);
                if let Some(r) = self.reach.as_mut() {
                    r.to = to;
                }
                cx.announce(format!("{}, {}", self.grid.cells[to], place(to)));
            }
            Msg::Mark => {
                self.miss.clear();
                let at = self.cursor.unwrap_or(0);
                self.cursor = Some(at);
                match self.reach {
                    Some(r) if r.from == at => (self.reach, self.tapped) = (None, false),
                    Some(_) => self.read(cx),
                    None => {
                        (self.reach, self.tapped) = (Some(Reach { from: at, to: at }), true);
                        cx.sfx(Sfx::Pick);
                    }
                }
            }
            Msg::Show => {
                if let Some(i) = (0..self.words.len()).find(|i| self.open(*i)) {
                    self.clear();
                    self.shown.push(i);
                    self.close(i, false, cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => {
                let page = start("Find words in a grid of characters. You get only their meanings.", Msg::Start)
                    .sign("find")
                    .kid(book::chooser(vx.env, Msg::From));
                let page = if self.next.0.is_empty() { page.closed("This list needs a word of two or more characters.") } else { page };
                page.view()
            }
            Stage::Done => {
                let missed = self.run.missed();
                let rows = self.words.iter().filter(|w| missed.contains(&w.id.as_str()));
                end(&self.run, Msg::Start)
                    .review("Look at these again", rows.map(|w| screen::word_row(vx, &w.w, &w.en)).collect())
                    .kid(book::chooser(vx.env, Msg::From))
                    .view()
            }
            stage => self.search(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "searching",
            Stage::Told => "told",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            run: self.run.clone(),
            words: self.words.iter().map(|w| w.id.clone()).collect(),
            grid: self.grid.clone(),
            found: self.found.clone(),
            shown: self.shown.clone(),
        })
    }
}

impl App {
    fn board(&self, told: bool) -> Node<Msg> {
        let held = self.reach.map_or(vec![], |r| line(r.from, r.to));
        let of = |all: &[usize], k: usize| all.iter().any(|i| self.grid.places[*i].contains(&k));
        let cells = self.grid.cells.iter().enumerate().map(|(k, c)| {
            let look = match () {
                () if held.contains(&k) => "held",
                () if self.miss.contains(&k) => "miss",
                () if of(&self.found, k) => "found",
                () if of(&self.shown, k) => "shown",
                () => "",
            };
            span().class("spot").class(look).class_if(self.cursor == Some(k), "at").zh().text(c.to_string())
        });
        let inside = div().class("spots").hidden_from_readers().kids(cells);
        let label = format!("Grid of {SIDE} by {SIDE} characters, {} of {} words found", self.found.len(), self.words.len());
        if told {
            return div().class("grid").id("grid").role("img").aria(label).kid(inside);
        }
        let side = SIDE as f32 * CELL;
        let key = |e: &Event| {
            Some(match e.key.as_str() {
                "ArrowLeft" => Msg::Go(0, -1),
                "ArrowRight" => Msg::Go(0, 1),
                "ArrowUp" => Msg::Go(-1, 0),
                "ArrowDown" => Msg::Go(1, 0),
                "Enter" | " " if !e.repeat => Msg::Mark,
                "Escape" => Msg::Drop,
                _ => return None,
            })
        };
        let last = |e: &Event| e.at.last().map(|s| [s.x, s.y]);
        let pen = self.cursor.map(|k| format!("{},{}", (k % SIDE) as f32 * CELL + CELL / 2.0, (k / SIDE) as f32 * CELL + CELL / 2.0));
        div()
            .class("grid")
            .id("grid")
            .role("application")
            .aria(format!("{label}. Arrow keys move, Enter marks the first and the last character of a word."))
            .attr("tabindex", "0")
            .attr("viewBox", format!("0 0 {side} {side}"))
            .attr("data-cell", CELL.to_string())
            .attr("data-pen", pen.unwrap_or_default())
            .on(On::Down, move |e: &Event| last(e).map(Msg::Down))
            .on(On::Move, move |e: &Event| last(e).map(Msg::Move))
            .on(On::Up, |_: &Event| Some(Msg::Up))
            .on(On::Cancel, |_: &Event| Some(Msg::Drop))
            .on(On::Focus, |_: &Event| Some(Msg::Focus(true)))
            .on(On::Blur, |_: &Event| Some(Msg::Focus(false)))
            .on_key(key)
            .kid(inside)
    }

    fn clues(&self, vx: &Vx) -> Node<Msg> {
        let clue = |(i, w): (usize, &Word)| {
            let known = !self.open(i);
            let found = self.found.contains(&i);
            el("li")
                .class("clue")
                .class_if(found, "found")
                .class_if(known && !found, "shown")
                .id(format!("clue-{i}"))
                .kid(span().class("en").kid(zh::mixed(&w.en)))
                .kid(when(known, || span().class("line small").kid(zh::said(w, vx.ruby))))
                .kid(when(!known, || span().class("count").text(format!("{} characters", w.w.chars().count()))))
                .kid(when(found, || icon("check")))
        };
        el("ul").class("clues").aria("Meanings").kids(self.words.iter().enumerate().map(clue))
    }

    fn search(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let body = div()
            .class("scene top")
            .kid(h2("Find the word for each meaning").class("ask"))
            .kid(div().class("search").kid(self.board(told)).kid(self.clues(vx)));
        let foot = if told {
            let (n, all) = (self.found.len(), self.words.len());
            let head = if n == all { "You found them all".to_string() } else { format!("You found {n} of {all}") };
            verdict(n == all, head).next("See the result", Msg::Next).view()
        } else {
            let say = match (&self.reach, self.tapped) {
                _ if !self.miss.is_empty() => "Not one of the words. Look again.",
                (Some(_), true) => "Now press the last character.",
                _ => "Words go across or down.",
            };
            dock(say, vec![btn("Show me one").class("btn").id("show").hotkey("h").on_click(Msg::Show)])
        };
        screen::scene(self.run.strip(), body, foot)
    }
}

ts_kit::applet!(App);
