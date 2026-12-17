//! Word search and anagram: put the mixed characters of a word in order, or find words in a
//! square of characters.

pub mod grid;
pub mod words;

use grid::*;
use ts_kit::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Order,
    Search,
}

/// The word whose characters are mixed. Tile `i` shows character `i` of the word.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub tiles: Tiles,
    /// Wrong orders, and characters the applet has placed.
    pub tries: u32,
    pub hints: u32,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    mode: Mode,
    run: Run,
    cards: Vec<Card>,
    item: Item,
    grid: Grid,
    told: Option<usize>,
}

pub struct App {
    pub mode: Mode,
    pub run: Run,
    /// The words of the round. In the first mode they come in the order of the run.
    pub cards: Vec<Card>,
    pub item: Item,
    /// A wrong order is on the screen, and this many characters at its start are right.
    pub slip: Option<usize>,
    pub grid: Grid,
    /// The word of the square that was found last, until the next press.
    pub told: Option<usize>,
    /// The first square of a word, when the learner presses the two ends one after the other.
    pub from: Option<usize>,
    /// The square the keyboard is on.
    pub here: usize,
    /// The line under the finger.
    drag: Option<(usize, usize)>,
    /// Characters the learner marked that are none of the words.
    pub miss: Option<String>,
    speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Mode(Mode),
    Start,
    Tiles(TilesMsg),
    /// The wrong characters go back.
    Back,
    /// Place the next character, or show where a word begins.
    Hint,
    Press(usize),
    Go(usize),
    Down(usize),
    Over(usize),
    Up,
    Cancel,
    Play,
    Sound(Sound),
    Next,
}

impl App {
    /// The word on the screen, or the one that was found last.
    pub fn word(&self) -> Option<&Card> {
        match self.mode {
            Mode::Order => self.cards.get(self.run.at()),
            Mode::Search => self.told.and_then(|i| self.grid.words.get(i)).map(|p| &p.card),
        }
    }
    fn say(&mut self, cx: &mut Cx<Msg>) {
        let Some(c) = self.word() else { return };
        let clip = match cx.env.word(&c.w) {
            Some(w) => cx.env.clip_word(w),
            None => cx.env.clip(&[Tok::new(&c.w)]),
        };
        self.speaker.play(cx, Play::one(clip), Msg::Sound);
    }

    // ------------------------------------------------------------ characters in order

    /// Mixes the characters of the word that the round has reached.
    fn mix(&mut self, cx: &mut Cx<Msg>) {
        let Some(c) = self.word() else { return };
        let word: Vec<char> = c.w.chars().collect();
        let mut order: Vec<usize> = (0..word.len()).collect();
        // A word with the same character twice can look right although the numbers are mixed.
        for _ in 0..50 {
            cx.rng.shuffle(&mut order);
            if order.iter().map(|i| word[*i]).ne(word.iter().copied()) {
                break;
            }
        }
        cx.focus(format!("tile-{}", order[0]));
        self.item = Item { tiles: Tiles::bank(order), tries: 0, hints: 0 };
        self.slip = None;
        self.speaker.reset();
    }
    /// How many characters at the start of the row are right.
    fn good(&self) -> usize {
        let word: Vec<char> = self.word().map(|c| c.w.chars().collect()).unwrap_or_default();
        self.item.tiles.row.iter().zip(&word).take_while(|(i, c)| word.get(**i) == Some(c)).count()
    }
    /// Called after every move: a full row is an answer.
    fn look(&mut self, cx: &mut Cx<Msg>) {
        if self.item.tiles.left() > 0 {
            return;
        }
        let good = self.good();
        if good == self.item.tiles.row.len() {
            self.solved(cx);
            return;
        }
        self.item.tries += 1;
        self.slip = Some(good);
        feel::wrong(cx, "row");
        cx.after(900.0, Msg::Back);
    }
    fn back(&mut self, cx: &mut Cx<Msg>) {
        if let Some(good) = self.slip.take() {
            self.item.tiles.row.truncate(good);
            cx.sfx(Sfx::Whoosh);
            if let Some(i) = self.item.tiles.bank.iter().find(|i| !self.item.tiles.row.contains(i)) {
                cx.focus(format!("tile-{i}"));
            }
        }
    }
    fn solved(&mut self, cx: &mut Cx<Msg>) {
        let Some(c) = self.word().cloned() else { return };
        let (tries, hints) = (self.item.tries, self.item.hints);
        let right = tries == 0 && hints == 0;
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Half }, "word");
        let mut r = Scored::new(&c.id).right(right).ms(ms).hints(hints).word(&c.w).skill(Skill::Recognise);
        r = r.with("mode", "order").with("tries", tries);
        if !right {
            r = r.error(ErrorType::Order);
        }
        cx.result(r);
        self.say(cx);
    }

    // ------------------------------------------------------------ words in the square

    fn hide(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let other = words::filler(&env);
        let mut cards = words::to_hide(cx);
        // With fewer words there is always a square that works.
        self.grid = loop {
            if let Some(g) = Grid::build(&cards, &other, &env.lex, &mut cx.rng) {
                break g;
            }
            if cards.pop().is_none() {
                break Grid::default();
            }
        };
        self.cards = self.grid.words.iter().map(|p| p.card.clone()).collect();
        (self.told, self.from, self.drag, self.miss, self.here) = (None, None, None, None, 0);
        cx.focus("sq-0");
    }
    fn press(&mut self, i: usize, cx: &mut Cx<Msg>) {
        self.here = i;
        match self.from.take() {
            Some(f) if f == i => cx.sfx(Sfx::Tap),
            Some(f) if snap(f, i) == i => self.mark(f, i, cx),
            _ => {
                self.from = Some(i);
                cx.sfx(Sfx::Pick);
            }
        }
    }
    /// The learner marked the squares from `a` to `b`.
    fn mark(&mut self, a: usize, b: usize, cx: &mut Cx<Msg>) {
        self.from = None;
        match self.grid.between(a, b).filter(|i| !self.grid.words[*i].found) {
            Some(i) => {
                self.grid.words[i].found = true;
                let (id, w, hinted) = {
                    let p = &self.grid.words[i];
                    (p.card.id.clone(), p.card.w.clone(), p.hinted)
                };
                // Words are found in the order the learner chooses.
                let at = self.run.at();
                if let Some(j) = self.run.ids.iter().skip(at).position(|x| *x == id) {
                    self.run.ids.swap(at, at + j);
                }
                let ms = self.run.judge(cx, if hinted { Mark::Half } else { Mark::Right }, &format!("sq-{b}"));
                let r = Scored::new(id).right(true).ms(ms).hints(u32::from(hinted)).word(&w);
                cx.result(r.skill(Skill::Recognise).with("mode", "search"));
                self.told = Some(i);
                self.say(cx);
                if self.grid.words.iter().any(|p| !p.found) {
                    self.run.next(cx, json!({}));
                } else {
                    cx.focus("next");
                }
            }
            None => {
                let c = self.grid.chars();
                let mut squares = path(a, b);
                if a > b {
                    squares.reverse();
                }
                self.miss = Some(squares.into_iter().map(|i| c[i]).collect());
                cx.sfx(Sfx::Wrong);
                cx.buzz(30);
                cx.fx(Fx::Shake { at: "square".into() });
            }
        }
    }
    /// A new press ends what the last one showed.
    fn calm(&mut self) {
        if self.run.stage == Stage::Ask {
            (self.told, self.miss) = (None, None);
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 27,
        slug: "word-search",
        title: "Word search and anagram",
        how: "Put in order: press the characters of the word in the right order. Find in a square: mark a word by drawing over it, or press its first and its last character. Words run from left to right or from top to bottom.",
        packs: &[],
        states: &["idle", "playing", "solved", "done", "error"],
        note: "This is a light filler exercise. You recognise words here, but you do not have to recall them, so it teaches less than the other exercises. Use it for a short break.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut app = App {
            mode: cx.env.option("mode", Mode::default()),
            run: Run::default(),
            cards: vec![],
            item: Item::default(),
            slip: None,
            grid: Grid::default(),
            told: None,
            from: None,
            here: 0,
            drag: None,
            miss: None,
            speaker: Speaker::default(),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            app.mode = s.mode;
            let n = s.cards.get(s.run.at()).map_or(0, Card::len);
            let t = &s.item.tiles;
            let fits = match s.mode {
                _ if s.run.stage == Stage::Idle => true,
                _ if s.run.ids.len() != s.cards.len() => false,
                Mode::Order => t.bank.len() == n && (0..n).all(|i| t.bank.contains(&i)) && t.row.iter().all(|i| *i < n),
                Mode::Search => s.grid.is_whole() && s.told.is_none_or(|i| i < s.grid.words.len()),
            };
            if fits {
                (app.run, app.cards, app.item, app.grid, app.told) = (s.run, s.cards, s.item, s.grid, s.told);
                app.run.resume(cx.now);
                if app.mode == Mode::Order && app.run.stage == Stage::Ask && app.item.tiles.left() == 0 {
                    // The page was closed while a wrong order was on the screen.
                    let good = app.good();
                    app.item.tiles.row.truncate(good);
                }
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        let asking = self.run.stage == Stage::Ask;
        match msg {
            Msg::Mode(m) => self.mode = m,
            Msg::Start => {
                match self.mode {
                    Mode::Order => self.cards = words::to_order(cx),
                    Mode::Search => self.hide(cx),
                }
                self.run = Run::start(self.cards.iter().map(|c| c.id.clone()).collect(), cx.now);
                if self.mode == Mode::Order {
                    self.mix(cx);
                }
            }
            Msg::Tiles(m) if asking => {
                if self.slip.is_some() {
                    self.back(cx);
                } else {
                    self.item.tiles.update(m, cx);
                    self.look(cx);
                }
            }
            Msg::Back if asking => self.back(cx),
            Msg::Hint if asking && self.mode == Mode::Order => {
                self.slip = None;
                let good = self.good();
                self.item.tiles.row.truncate(good);
                let word: Vec<char> = self.word().map(|c| c.w.chars().collect()).unwrap_or_default();
                let next =
                    self.item.tiles.bank.iter().copied().find(|i| !self.item.tiles.row.contains(i) && word.get(*i) == word.get(good));
                if let Some(i) = next {
                    self.item.hints += 1;
                    self.item.tiles.row.push(i);
                    cx.sfx(Sfx::Drop);
                    self.look(cx);
                }
            }
            Msg::Hint if asking => {
                self.calm();
                if let Some(p) = self.grid.words.iter_mut().find(|p| !p.found && !p.hinted) {
                    p.hinted = true;
                    self.here = p.at;
                    cx.sfx(Sfx::Pick);
                    cx.focus(format!("sq-{}", p.at));
                    cx.fx(Fx::Pop { at: format!("sq-{}", p.at) });
                }
            }
            Msg::Press(i) if asking => {
                self.calm();
                self.press(i, cx);
            }
            Msg::Go(i) => {
                self.here = i;
                cx.focus(format!("sq-{i}"));
            }
            Msg::Down(i) if asking => {
                self.calm();
                self.drag = Some((i, i));
            }
            Msg::Over(i) => {
                if let Some((a, b)) = self.drag {
                    let to = snap(a, i);
                    if to != b {
                        self.drag = Some((a, to));
                        // A drawn line is a new mark, not the second half of two presses.
                        self.from = None;
                        cx.sfx(Sfx::Tick);
                    }
                }
            }
            Msg::Up => match self.drag.take() {
                Some((a, b)) if a == b => self.press(a, cx),
                Some((a, b)) => self.mark(a, b, cx),
                None => {}
            },
            Msg::Cancel => self.drag = None,
            Msg::Play => self.say(cx),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Next if self.run.stage == Stage::Told => {
                let name = if self.mode == Mode::Order { "order" } else { "search" };
                let helped = self.run.count(Mark::Half);
                if self.run.next(cx, json!({ "mode": name, "misses": helped })) {
                    self.told = None;
                } else {
                    self.mix(cx);
                }
            }
            _ => {}
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match (self.run.stage, self.mode) {
            (Stage::Idle, _) => {
                let lead = match self.mode {
                    Mode::Order => "The characters of a word are mixed up. Put them in the right order.",
                    Mode::Search => "Six words are hidden in a square of characters. You see their meanings. Find the words.",
                };
                start(lead, Msg::Start)
                    .mark(vx, "找", "ㄓㄠˇ", "find")
                    .kid(choice(
                        "What to do",
                        vec![
                            ("Put in order".into(), self.mode == Mode::Order, Msg::Mode(Mode::Order)),
                            ("Find in a square".into(), self.mode == Mode::Search, Msg::Mode(Mode::Search)),
                        ],
                    ))
                    .kid(p("A light filler exercise for a short break. Other exercises teach more.").class("light"))
                    .view()
            }
            (Stage::Done, _) => self.end(vx),
            (_, Mode::Order) => self.order(vx),
            (_, Mode::Search) => self.search(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask if self.told.is_some() => "solved",
            Stage::Ask => "playing",
            Stage::Told => "solved",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            mode: self.mode,
            run: self.run.clone(),
            cards: self.cards.clone(),
            item: self.item.clone(),
            grid: self.grid.clone(),
            told: self.told
        })
    }
}

/// The square under a point of the canvas, which is `SIDE * 100` units wide.
fn square_at(e: &Event) -> usize {
    let of = |v: f32| ((v / 100.0).max(0.0) as usize).min(SIDE - 1);
    let s = e.last();
    of(s.y) * SIDE + of(s.x)
}

impl App {
    fn order(&self, vx: &Vx) -> Node<Msg> {
        let Some(c) = self.word() else { return empty() };
        let told = self.run.stage == Stage::Told;
        let (chars, syl) = (c.w.chars().collect::<Vec<_>>(), c.syl());
        let ask = h2("Put the characters in order").class("ask");
        let clue = p(c.en.clone()).class("clue");
        if told {
            let body = div()
                .class("scene mix")
                .kid(clue)
                .kid(zh::cells(&c.w, &syl, vx.ruby).class("large").id("word"))
                .kid(self.speaker.button("Play the word", Msg::Play))
                .kid(self.speaker.voice());
            let head = match (self.item.tries, self.item.hints) {
                (0, 0) => "Right".to_string(),
                (0, 1) => "Solved with 1 character placed for you".to_string(),
                (0, h) => format!("Solved with {h} characters placed for you"),
                (1, _) => "Solved after 1 wrong order".to_string(),
                (t, _) => format!("Solved after {t} wrong orders"),
            };
            let v = verdict(true, head).kid(screen::word_row(vx, &c.w, &c.en));
            return screen::scene(
                self.run.strip(),
                body,
                v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view(),
            );
        }
        let face = |i: usize| {
            let (c, one) = (chars.get(i).copied().unwrap_or(' ').to_string(), syl.get(i).cloned());
            let mark = self.slip.and_then(|good| self.item.tiles.row.iter().position(|x| *x == i).map(|at| at < good));
            let ruby = if syl.len() == chars.len() { vx.ruby } else { Ruby::None };
            let node = zh::chars(&c, one.as_slice(), ruby).zh();
            Face { name: c.into(), node, role: None, mark }
        };
        let body =
            div().class("scene mix").kid(ask).kid(clue).kid(self.item.tiles.view(true, "Press the first character", face, Msg::Tiles));
        let note = match self.slip {
            Some(0) => "Not this order. No character at the start is right.".to_string(),
            Some(1) => "Not this order. Only the first character is right.".to_string(),
            Some(n) => format!("Not this order. The first {n} characters are right."),
            None if self.item.tries > 0 => "Try another order.".to_string(),
            None => "Press the characters, or drag them.".to_string(),
        };
        let hint = btn("Place the next one").class("btn").id("hint").hotkey("h").on_click(Msg::Hint);
        screen::scene(self.run.strip(), body, dock(note, vec![hint]))
    }

    fn search(&self, vx: &Vx) -> Node<Msg> {
        let body = div().class("scene").kid(self.square(vx)).kid(self.clues(vx));
        let hint = btn("Show a first character")
            .class("btn")
            .id("hint")
            .hotkey("h")
            .disabled(self.grid.words.iter().all(|p| p.found || p.hinted))
            .on_click(Msg::Hint);
        let bar = if let Some(c) = self.word() {
            let v = verdict(true, "Found").kid(screen::word_row(vx, &c.w, &c.en));
            let last = self.run.stage == Stage::Told;
            if last { v.next("See the result", Msg::Next) } else { v.button(hint) }.view()
        } else {
            match (&self.miss, self.from) {
                (Some(w), _) => {
                    let line = el("p").kid(span().zh().text(w.clone())).text(" is not one of the words.");
                    verdict(Told::Bad, "Not here").kid(line).button(hint).view()
                }
                (None, Some(_)) => dock("Now press the last character of the word.", vec![hint]),
                _ => dock("Draw over a word, or press its first and last character.", vec![hint]),
            }
        };
        screen::scene(self.run.strip(), body, bar).class("find")
    }

    fn square(&self, _vx: &Vx) -> Node<Msg> {
        let words = &self.grid.words;
        let buttons = self.grid.text.chars().enumerate().map(|(i, c)| {
            let hint = words.iter().find(|p| p.hinted && !p.found && p.at == i);
            let mut name = format!("{c}, row {} column {}", i / SIDE + 1, i % SIDE + 1);
            if let Some(p) = hint {
                name = format!("{name}. First character of “{}”", p.card.en);
            }
            if words.iter().any(|p| p.found && p.squares().contains(&i)) {
                name.push_str(". Found");
            }
            let (x, y) = (i % SIDE, i / SIDE);
            button()
                .class("sq")
                .class_if(self.from == Some(i), "from")
                .class_if(hint.is_some(), "hint")
                .id(format!("sq-{i}"))
                .attr("tabindex", if i == self.here { "0" } else { "-1" })
                .aria(name)
                .pressed(self.from == Some(i))
                .kid(span().zh().text(c.to_string()))
                .on_click(Msg::Press(i))
                .on_key(move |e| match e.key.as_str() {
                    "ArrowLeft" if x > 0 => Some(Msg::Go(i - 1)),
                    "ArrowRight" if x + 1 < SIDE => Some(Msg::Go(i + 1)),
                    "ArrowUp" if y > 0 => Some(Msg::Go(i - SIDE)),
                    "ArrowDown" if y + 1 < SIDE => Some(Msg::Go(i + SIDE)),
                    _ => None,
                })
        });
        let mid = |i: usize| [(i % SIDE) as f32 * 100.0 + 50.0, (i / SIDE) as f32 * 100.0 + 50.0];
        let line = |a: usize, b: usize, ink: Ink| Draw::line(vec![mid(a), mid(b)], ink, 78.0).alpha(0.26);
        let mut ops: Vec<Draw> = words.iter().filter(|p| p.found).map(|p| line(p.at, p.end(), Ink::Ok)).collect();
        let keys = self.from.map(|f| (f, snap(f, self.here)));
        if let Some((a, b)) = self.drag.or(keys.filter(|(a, b)| a != b)) {
            ops.push(line(a, b, Ink::Accent));
        }
        let size = SIDE as f32 * 100.0;
        let top = canvas(size, size, ops)
            .id("draw")
            .hidden_from_readers()
            .on(On::Down, |e| Some(Msg::Down(square_at(e))))
            .on(On::Move, |e| Some(Msg::Over(square_at(e))))
            .on(On::Up, |_| Some(Msg::Up))
            .on(On::Cancel, |_| Some(Msg::Cancel));
        div()
            .class("square")
            .id("square")
            .kid(div().class("cellsq").role("group").aria("Square of characters").kids(buttons))
            .kid(when(self.run.stage == Stage::Ask, || top))
    }

    /// The meanings to look for. A word that was found takes the place of its empty squares.
    fn clues(&self, vx: &Vx) -> Node<Msg> {
        ul().class("clues").kids(self.grid.words.iter().map(|p| {
            let n = p.card.len();
            li().kid(if p.found {
                zh::line(&[Tok::new(&p.card.w)]).view(vx)
            } else {
                let first = if p.hinted { ". The first one is marked in the square" } else { "" };
                span()
                    .class("marks")
                    .role("img")
                    .aria(format!("{n} characters{first}"))
                    .kids((0..n).map(|k| el("i").class_if(k == 0 && p.hinted, "hint")))
            })
            .kid(span().class("en").text(p.card.en.clone()))
        }))
    }

    fn end(&self, vx: &Vx) -> Node<Msg> {
        let (right, n) = (self.run.count(Mark::Right), self.run.marks.len());
        let score = match self.mode {
            Mode::Order => format!("{right} of {n} right at once"),
            Mode::Search if right == n => format!("All {n} words found"),
            Mode::Search => format!("All {n} words found, {} with a hint", n - right),
        };
        let missed = self.run.missed();
        let rows = self.cards.iter().filter(|c| missed.contains(&c.id.as_str())).map(|c| screen::word_row(vx, &c.w, &c.en));
        end(&self.run, Msg::Start).score(score).review("Look at these again", rows.collect()).view()
    }
}

ts_kit::applet!(App);
