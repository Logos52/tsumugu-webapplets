//! Four-way match board: the characters, the reading, the sound and the meaning of four words
//! lie mixed on one board. Tiles of the same word join into one stack.

pub mod board;

use board::*;
use ts_kit::prelude::*;

/// What the last press did. It stays on the screen until the next press.
#[derive(Clone, Debug, PartialEq)]
pub enum Last {
    Right(usize),
    /// The two stacks, and what the first one goes with: what it shows, and the words it fits.
    Wrong {
        pair: (usize, usize),
        show: Kind,
        of: usize,
        want: Kind,
        words: Vec<usize>,
    },
}

/// Tiles on their way from one place to another.
#[derive(Clone, Debug, PartialEq)]
struct Flight {
    tiles: Vec<usize>,
    from: usize,
    to: usize,
    no: usize,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    run: Run,
    board: Board,
    joins: usize,
    misses: usize,
    by_word: Vec<usize>,
}

pub struct App {
    pub run: Run,
    pub board: Board,
    pub held: Option<usize>,
    pub last: Option<Last>,
    /// Right pairs and wrong pairs so far, and the wrong ones each word took part in.
    pub joins: usize,
    pub misses: usize,
    by_word: Vec<usize>,
    speaker: Speaker,
    sounding: Option<usize>,
    flight: Option<Flight>,
    say: Option<u32>,
    since: f64,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Press(usize),
    /// One stack was dropped on another.
    Put(usize, usize),
    /// An arrow key, pressed on a stack.
    Go(usize, i32, i32),
    Say(usize),
    Sound(Sound),
    Finish,
}

impl App {
    fn play(&mut self, cx: &mut Cx<Msg>, id: usize) {
        let Some(c) = self.board.get(id).map(|s| &self.board.cards[s.word()]) else { return };
        let clip = match cx.env.word(&c.w) {
            Some(w) => cx.env.clip_word(w),
            None => cx.env.clip(&[Tok::new(&c.w)]),
        };
        self.speaker.play(cx, Play::one(clip), Msg::Sound);
        self.sounding = Some(id);
    }
    fn press(&mut self, id: usize, cx: &mut Cx<Msg>) {
        let Some(s) = self.board.get(id).cloned() else { return };
        self.last = None;
        self.flight = None;
        if let Some(t) = self.say.take() {
            cx.cancel(t);
        }
        if s.has(Kind::Sound) {
            self.play(cx, id);
        }
        if s.done() {
            self.held = None;
            return;
        }
        match self.held.and_then(|h| self.board.get(h)) {
            Some(h) if h.id == id => {
                self.held = None;
                cx.sfx(Sfx::Tap);
            }
            Some(h) if !self.board.same_kind(h, &s) => {
                let h = h.id;
                self.pair(h, id, true, cx);
            }
            _ => {
                self.held = Some(id);
                cx.sfx(Sfx::Pick);
            }
        }
    }
    /// The learner says that two stacks belong together.
    fn pair(&mut self, a: usize, b: usize, fly: bool, cx: &mut Cx<Msg>) {
        let (Some(x), Some(y)) = (self.board.get(a).cloned(), self.board.get(b).cloned()) else { return };
        self.held = None;
        let ms = (cx.now - self.since).max(0.0);
        self.since = cx.now;
        let (show, want) = facing(&x, &y);
        let right = self.board.fits(&x, &y);
        let word = x.fixed().or(if right { y.fixed() } else { None }).unwrap_or(x.word());
        let card = self.board.cards[word].clone();
        let by_ear = show == Kind::Sound || want == Kind::Sound;
        let mut r = Scored::new(&card.id).right(right).ms(ms).word(&card.w);
        r = r.skill(if by_ear { Skill::Listen } else { Skill::Recognise }).with("mode", format!("{}-{}", show.name(), want.name()));
        if !right {
            let other = y.word();
            r = r.error(self.error(word, other, show, want)).with("chosen", self.board.cards[other].w.as_str());
            cx.result(r);
            self.misses += 1;
            self.by_word[word] += 1;
            self.by_word[other] += 1;
            let words = if x.fixed().is_none() {
                (0..self.board.cards.len()).filter(|w| self.board.same_sound(*w, word)).collect()
            } else {
                vec![word]
            };
            self.last = Some(Last::Wrong { pair: (a, b), show, of: word, want, words });
            feel::wrong(cx, &format!("tile-{a}"));
            cx.fx(Fx::Shake { at: format!("tile-{b}") });
            return;
        }
        cx.result(r);
        self.joins += 1;
        self.board.join(a, b);
        self.last = Some(Last::Right(b));
        let moved: Vec<usize> = x.tiles.iter().copied().filter(|t| !y.has(Tile::of(*t).kind)).collect();
        self.flight = fly.then_some(Flight { tiles: moved, from: x.at, to: y.at, no: self.joins });
        cx.focus(format!("tile-{b}"));
        let size = self.board.get(b).map_or(0, |s| s.tiles.len());
        if size == KINDS.len() {
            self.complete(b, cx);
        } else {
            // The note rises with every tile of the stack.
            cx.sfx(Sfx::Combo(size as u8));
            cx.buzz(12);
            cx.fx(Fx::Pop { at: format!("tile-{b}") });
        }
    }
    /// All four tiles of a word are joined.
    fn complete(&mut self, id: usize, cx: &mut Cx<Msg>) {
        let Some(word) = self.board.get(id).map(Stack::word) else { return };
        // Words are completed in the order the learner chooses.
        let at = self.run.at();
        if let Some(j) = self.run.ids.iter().skip(at).position(|i| *i == self.board.cards[word].id) {
            self.run.ids.swap(at, at + j);
        }
        let mark = if self.by_word[word] == 0 { Mark::Right } else { Mark::Half };
        self.run.judge(cx, mark, &format!("tile-{id}"));
        self.say = Some(cx.after(380.0, Msg::Say(id)));
        if self.board.cleared() {
            cx.after(1300.0, Msg::Finish);
        } else {
            self.run.next(cx, json!({}));
        }
    }
    fn finish(&mut self, cx: &mut Cx<Msg>) {
        if self.run.stage == Stage::Told && self.board.cleared() {
            (self.last, self.flight) = (None, None);
            self.run.next(cx, json!({ "misses": self.misses, "pairs": self.joins }));
        }
    }
    fn error(&self, a: usize, b: usize, show: Kind, want: Kind) -> ErrorType {
        if !show.shared() && !want.shared() || self.board.same_sound(a, b) {
            return ErrorType::Meaning;
        }
        let (a, b) = (self.board.cards[a].syl(), self.board.cards[b].syl());
        let same = a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.base == y.base);
        if same { ErrorType::Tone } else { ErrorType::Syllable }
    }
}

/// What a pair is about: the clearest thing the first stack shows, and the clearest thing that
/// the second stack adds to it.
fn facing(a: &Stack, b: &Stack) -> (Kind, Kind) {
    let order = [Kind::Characters, Kind::Meaning, Kind::Reading, Kind::Sound];
    let show = order.into_iter().find(|k| a.has(*k)).unwrap_or(Kind::Characters);
    let want = order.into_iter().find(|k| b.has(*k) && !a.has(*k)).unwrap_or(Kind::Meaning);
    (show, want)
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 7,
        slug: "four-way-match-board",
        title: "Four-way match board",
        how: "Each word has four tiles: its characters, its reading, its sound and its meaning. Press two tiles of the same word to join them, or drag one onto the other. The board is cleared when all four words are complete.",
        packs: &[],
        states: &["idle", "board", "one-selected", "pair-right", "pair-wrong", "done", "error"],
        note: "Matching is light practice. It helps most while the words are new. Later, recalling them without choices helps more.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut app = App {
            run: Run::default(),
            board: Board::default(),
            held: None,
            last: None,
            joins: 0,
            misses: 0,
            by_word: vec![0; WORDS],
            speaker: Speaker::default(),
            sounding: None,
            flight: None,
            say: None,
            since: cx.now,
        };
        if let Some(s) =
            saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()).filter(|s| s.board.is_whole() && s.by_word.len() == WORDS)
        {
            (app.run, app.board, app.joins, app.misses, app.by_word) = (s.run, s.board, s.joins, s.misses, s.by_word);
            app.run.resume(cx.now);
            // The page was closed between the last pair and the last screen.
            app.finish(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let cards = choose(cx);
                self.run = Run::start(cards.iter().map(|c| c.id.clone()).collect(), cx.now);
                self.by_word = vec![0; cards.len()];
                self.board = Board::new(cards, &mut cx.rng);
                (self.held, self.last, self.flight, self.joins, self.misses) = (None, None, None, 0, 0);
                self.since = cx.now;
                if let Some(s) = self.board.stacks.iter().min_by_key(|s| s.at) {
                    cx.focus(format!("tile-{}", s.id));
                }
            }
            Msg::Press(id) => self.press(id, cx),
            Msg::Put(a, b) => {
                let (Some(x), Some(y)) = (self.board.get(a), self.board.get(b)) else { return };
                if a == b || x.done() || y.done() {
                    return;
                }
                let same = self.board.same_kind(x, y);
                (self.last, self.flight) = (None, None);
                if same {
                    self.held = Some(b);
                    cx.sfx(Sfx::Pick);
                } else {
                    self.pair(a, b, false, cx);
                }
            }
            Msg::Go(id, dx, dy) => {
                if let Some(to) = self.board.get(id).and_then(|s| self.board.toward(s.at, dx, dy)) {
                    cx.focus(format!("tile-{to}"));
                }
            }
            Msg::Say(id) => {
                self.say = None;
                // When the last tile was the sound, the word is being heard already.
                if !self.speaker.on {
                    self.play(cx, id);
                }
            }
            Msg::Sound(s) => {
                if self.speaker.hear(&s) {
                    self.sounding = None;
                }
            }
            Msg::Finish => self.finish(cx),
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("Four words lie on the board, each in four tiles: characters, reading, sound and meaning. Join the tiles that belong together.", Msg::Start)
                .mark(vx, "配", "ㄆㄟˋ", "pair")
                .kid(p("Some of the words sound alike.").class("muted"))
                .view(),
            Stage::Done => self.end(vx),
            _ => screen::scene(self.run.strip(), self.sheet(vx), self.dock(vx)),
        }
    }

    fn state(&self) -> &'static str {
        match (self.run.stage, &self.last) {
            (Stage::Idle, _) => "idle",
            (Stage::Done, _) => "done",
            (_, Some(Last::Right(_))) => "pair-right",
            (_, Some(Last::Wrong { .. })) => "pair-wrong",
            _ if self.held.is_some() => "one-selected",
            _ => "board",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            run: self.run.clone(),
            board: self.board.clone(),
            joins: self.joins,
            misses: self.misses,
            by_word: self.by_word.clone()
        })
    }
}

/// The square of a place, as a style.
fn square(at: usize) -> String {
    format!("grid-area:{}/{}", at / 4 + 1, at % 4 + 1)
}

impl App {
    fn sheet(&self, vx: &Vx) -> Node<Msg> {
        let mut list: Vec<&Stack> = self.board.stacks.iter().collect();
        list.sort_by_key(|s| s.at);
        let places = self.board.cards.len() * 4;
        let bare = |i: usize| self.board.stacks.iter().all(|s| s.at != i);
        let spots = (0..places)
            .map(|i| el("i").class("spot").class_if(!bare(i), "under").style(square(i)).key(format!("p{i}")).hidden_from_readers());
        let mut board = div().class("four").role("group").aria("Board").kids(spots).kids(list.iter().map(|s| self.stack(vx, s)));
        if let Some(f) = self.flight.as_ref().filter(|_| !vx.still) {
            let step = |n: usize| ((n % 4) as i32, (n / 4) as i32);
            let ((x, y), (tx, ty)) = (step(f.from), step(f.to));
            let faces = self.face(vx, &f.tiles);
            board = board.kid(
                span()
                    .class("tile fly")
                    .class_if(f.tiles.len() > 1, "many")
                    .key(format!("f{}", f.no))
                    .style(format!("{};--dx:{};--dy:{}", square(f.to), x - tx, y - ty))
                    .hidden_from_readers()
                    .kids(faces),
            );
        }
        div().class("scene").kid(div().class("sheet").kid(board)).kid(self.speaker.voice().style("min-height:1.45em"))
    }

    fn stack(&self, vx: &Vx, s: &Stack) -> Node<Msg> {
        let (id, done) = (s.id, s.done());
        let wrong = matches!(&self.last, Some(Last::Wrong { pair, .. }) if pair.0 == id || pair.1 == id);
        let mut name = self.name(vx, s);
        if done {
            name.push_str(". Complete");
        }
        if wrong {
            name.push_str(". Not a pair");
        }
        let mut n = button()
            .class("tile")
            .class_if(s.tiles.len() > 1, "many")
            .class_if(s.has(Kind::Characters) && s.has(Kind::Meaning), "full")
            .class_if(done, "right")
            .class_if(wrong, "wrong")
            .class_if(self.held == Some(id), "picked")
            .class_if(self.sounding == Some(id), "on")
            .id(format!("tile-{id}"))
            .key(format!("t{id}"))
            .style(square(s.at))
            .aria(name)
            .on_click(Msg::Press(id))
            .on_key(move |e| match e.key.as_str() {
                "ArrowLeft" => Some(Msg::Go(id, -1, 0)),
                "ArrowRight" => Some(Msg::Go(id, 1, 0)),
                "ArrowUp" => Some(Msg::Go(id, 0, -1)),
                "ArrowDown" => Some(Msg::Go(id, 0, 1)),
                // Without this the space bar would pick the tile up and a sound tile would stay silent.
                " " if !e.repeat => Some(Msg::Press(id)),
                _ => None,
            })
            .kids(self.face(vx, &s.tiles));
        if !done {
            n = n
                .pressed(self.held == Some(id))
                .drag(id.to_string())
                .zone(id.to_string(), move |e| e.payload.parse().ok().map(|a| Msg::Put(a, id)));
        }
        n
    }

    /// What lies on a stack: the reading goes beside the characters once both are there.
    fn face(&self, vx: &Vx, tiles: &[usize]) -> Vec<Node<Msg>> {
        let find = |k: Kind| tiles.iter().map(|t| Tile::of(*t)).find(|t| t.kind == k).map(|t| &self.board.cards[t.word]);
        let (han, read, sound, en) = (find(Kind::Characters), find(Kind::Reading), find(Kind::Sound), find(Kind::Meaning));
        let ruby = vx.ruby.always();
        let mut out = Vec::new();
        if let Some(c) = han {
            let n = c.w.chars().count().min(4);
            let r = if read.is_some() { ruby } else { Ruby::None };
            out.push(span().class(&format!("han n{n}")).class_if(read.is_some(), "read").zh().kid(zh::chars(&c.w, &c.syl(), r)).key("han"));
        } else if let Some(c) = read {
            out.push(match ruby {
                Ruby::Pinyin => span().class("rd py").text(c.py.clone()),
                _ => span().class("rd").zh().kids(c.syl().iter().map(zh::zhuyin)),
            });
            let last = out.len() - 1;
            out[last] = std::mem::replace(&mut out[last], empty()).hidden_from_readers().key("read");
        }
        if let Some(c) = en {
            let long = c.en.split(' ').any(|w| w.chars().count() > 9);
            out.push(span().class("en").class_if(long, "long").text(c.en.clone()).key("en"));
        }
        if sound.is_some() {
            out.push(icon("sound").key("sound"));
        }
        out
    }

    fn name(&self, vx: &Vx, s: &Stack) -> String {
        let c = &self.board.cards[s.word()];
        let part = |k: Kind| match k {
            Kind::Characters => c.w.clone(),
            Kind::Meaning => c.en.clone(),
            Kind::Reading => format!("reading {}", c.reading(vx.ruby.always())),
            // It does not say which word it is, so the place tells the sound tiles apart.
            Kind::Sound if s.tiles.len() == 1 => format!("sound, row {} column {}", s.at / 4 + 1, s.at % 4 + 1),
            Kind::Sound => "sound".into(),
        };
        let order = [Kind::Characters, Kind::Meaning, Kind::Reading, Kind::Sound];
        order.into_iter().filter(|k| s.has(*k)).map(part).collect::<Vec<_>>().join(", ")
    }

    fn dock(&self, vx: &Vx) -> Node<Msg> {
        match &self.last {
            None if self.held.is_some() => dock("Now press another tile of the same word.", vec![]),
            None => dock("Press a tile, then press another tile of the same word.", vec![]),
            Some(Last::Right(id)) => {
                let Some(s) = self.board.get(*id) else { return dock("", vec![]) };
                if s.done() {
                    let c = &self.board.cards[s.word()];
                    return verdict(true, "Word complete").kid(screen::word_row(vx, &c.w, &c.en)).view();
                }
                let left = s.missing().iter().map(|k| k.name()).collect::<Vec<_>>().join(" and ");
                verdict(true, "Right").text(format!("This word still needs its {left}.")).view()
            }
            Some(Last::Wrong { show, of, want, words, .. }) => {
                let mut line = el("p").kid(self.part(vx, *show, *of)).text(" goes with ");
                let mut seen: Vec<String> = Vec::new();
                for w in words {
                    let c = &self.board.cards[*w];
                    let same = if want.shared() { c.zy.clone() } else { c.w.clone() };
                    if seen.contains(&same) {
                        continue;
                    }
                    if !seen.is_empty() {
                        line = line.text(" or ");
                    }
                    line = line.kid(self.part(vx, *want, *w));
                    seen.push(same);
                }
                verdict(false, "Not the same word").kid(line.text(".")).view()
            }
        }
    }

    fn part(&self, vx: &Vx, k: Kind, word: usize) -> Node<Msg> {
        let c = &self.board.cards[word];
        match k {
            Kind::Characters => span().zh().text(c.w.clone()),
            Kind::Meaning => span().text(format!("“{}”", c.en)),
            Kind::Reading => span().zh().text(c.reading(vx.ruby.always()).to_string()),
            Kind::Sound => span().text("the sound ").kid(span().zh().text(c.reading(vx.ruby.always()).to_string())),
        }
    }

    fn end(&self, vx: &Vx) -> Node<Msg> {
        let n = self.misses;
        let score = match n {
            0 => "Board cleared with no wrong pair".to_string(),
            1 => "Board cleared with 1 wrong pair".to_string(),
            _ => format!("Board cleared with {n} wrong pairs"),
        };
        let mut order: Vec<usize> = (0..self.board.cards.len()).collect();
        order.sort_by_key(|w| std::cmp::Reverse(self.by_word[*w]));
        let rows = order.into_iter().map(|w| {
            let c = &self.board.cards[w];
            let row = screen::word_row(vx, &c.w, &c.en);
            if self.by_word[w] == 0 { row } else { row.kid(span().class("badc").text("mixed up")) }
        });
        let share = self.joins as f32 / (self.joins + n).max(1) as f32;
        end(&self.run, Msg::Start).score(score).share(share).review("The words of this board", rows.collect()).label("New board").view()
    }
}

ts_kit::applet!(App);
