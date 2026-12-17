//! Matching columns: every item on the left has one partner on the right. The learner joins
//! them with lines, then has the sheet checked.

pub mod sheet;

use sheet::*;
use ts_kit::packs::{DrillPack, QaItem};
use ts_kit::prelude::*;

#[derive(Serialize, Deserialize)]
struct Saved {
    mode: Mode,
    run: Run,
    sheets: Vec<Vec<Pair>>,
    cols: Columns,
    english: bool,
    right: usize,
    missed: Vec<Pair>,
}

pub struct App {
    pub mode: Mode,
    pub run: Run,
    /// The pairs of every sheet of the round. Item `i` on the left belongs to item `i` on the right.
    pub sheets: Vec<Vec<Pair>>,
    pub cols: Columns,
    /// The learner asked for the English of the questions and answers of this sheet.
    pub english: bool,
    /// Pairs that were right so far, and the ones that were not.
    pub right: usize,
    pub missed: Vec<Pair>,
    pub qa: Vec<QaItem>,
    since: f64,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Mode(Mode),
    Start,
    Cols(ColumnsMsg),
    /// An arrow key on an item: left side or not, its place in the column, and the step.
    Go(bool, usize, i32, bool),
    English,
    Check,
    Next,
}

impl App {
    pub fn sheet(&self) -> &[Pair] {
        self.sheets.get(self.run.at()).map_or(&[], Vec::as_slice)
    }
    fn question(&self, id: &str) -> Option<&QaItem> {
        self.qa.iter().find(|q| q.id == id)
    }
    /// Lays out the sheet that the round has reached.
    fn lay(&mut self, cx: &mut Cx<Msg>) {
        let left: Vec<usize> = (0..self.sheet().len()).collect();
        // Never the same order on both sides, or straight lines would be the answer.
        self.cols = Columns::new(left.clone(), cx.rng.scramble(&left));
        self.english = false;
        self.since = cx.now;
        cx.focus("left-0");
    }
    /// The next item that has no line yet, from the top.
    fn free(&self, left: bool) -> Option<usize> {
        let side = if left { &self.cols.left } else { &self.cols.right };
        side.iter().copied().find(|i| self.cols.partner(left, *i).is_none())
    }
    /// Moves the keyboard to where the next line starts or ends.
    fn lead(&self, cx: &mut Cx<Msg>) {
        let id = match self.cols.held {
            Some((left, _)) => self.free(!left).map(|i| format!("{}-{i}", if left { "right" } else { "left" })),
            None if self.cols.all_joined() => Some("check".into()),
            None => self.free(true).map(|i| format!("left-{i}")),
        };
        if let Some(id) = id {
            cx.focus(id);
        }
    }
    fn check(&mut self, cx: &mut Cx<Msg>) {
        let sheet = self.sheet().to_vec();
        let n = sheet.len();
        let ms = (cx.now - self.since).max(0.0) / n.max(1) as f64;
        let mut good = 0;
        for (i, p) in sheet.iter().enumerate() {
            let got = self.cols.partner(true, i).unwrap_or(i);
            let right = got == i;
            let mut r = Scored::new(&p.id).right(right).ms(ms).with("mode", self.mode.name());
            r = match self.mode {
                Mode::Answers => r.skill(Skill::Read).with("sentence", p.id.as_str()).hints(u32::from(self.english)),
                _ => r.word(&p.w).skill(Skill::Recognise),
            };
            if right {
                good += 1;
            } else {
                let other = &sheet[got];
                r = r.error(self.error(p, other)).with("chosen", if other.w.is_empty() { other.id.as_str() } else { other.w.as_str() });
                self.missed.push(p.clone());
            }
            cx.result(r);
        }
        self.right += good;
        let mark = match good {
            g if g == n => Mark::Right,
            g if g * 2 >= n => Mark::Half,
            _ => Mark::Wrong,
        };
        self.run.judge(cx, mark, "columns");
    }
    fn error(&self, a: &Pair, b: &Pair) -> ErrorType {
        if self.mode != Mode::Zhuyin {
            return ErrorType::Meaning;
        }
        let (a, b) = (a.syl(), b.syl());
        let same = a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.base == y.base);
        if same { ErrorType::Tone } else { ErrorType::Syllable }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 48,
        slug: "matching-columns",
        title: "Matching columns",
        how: "Press an item on the left, then its partner on the right. A line joins them. You can also drag an item onto its partner. Join an item again to change its line. When every item has a line, press Check.",
        packs: &["drills"],
        states: &["idle", "matching", "checked", "done", "error"],
        note: "Matching is light practice. Use it as a warm-up, then practise the same words without choices.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let qa = cx.env.pack::<DrillPack>("drills")?.qa;
        if qa.len() < Mode::Answers.size() {
            return Err(Fault::pack("drills", "it has too few questions"));
        }
        let mut app = App {
            mode: cx.env.option("mode", Mode::default()),
            run: Run::default(),
            sheets: vec![],
            cols: Columns::default(),
            english: false,
            right: 0,
            missed: vec![],
            qa,
            since: cx.now,
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            app.mode = s.mode;
            let known = s.mode != Mode::Answers || s.sheets.iter().flatten().chain(&s.missed).all(|p| app.question(&p.id).is_some());
            let n = s.sheets.get(s.run.at()).map_or(0, Vec::len);
            let full = |v: &[usize]| v.len() == n && (0..n).all(|i| v.contains(&i));
            let sound = s.run.stage == Stage::Idle || s.run.ids.len() == s.sheets.len() && full(&s.cols.left) && full(&s.cols.right);
            if known && sound {
                (app.run, app.sheets, app.cols, app.english, app.right, app.missed) =
                    (s.run, s.sheets, s.cols, s.english, s.right, s.missed);
                app.run.resume(cx.now);
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Mode(m) => self.mode = m,
            Msg::Start => {
                self.sheets = match self.mode {
                    Mode::Answers => questions(cx, &self.qa),
                    m => words(cx, m),
                };
                self.run = Run::start((1..=self.sheets.len()).map(|n| format!("sheet-{n}")).collect(), cx.now);
                (self.right, self.missed) = (0, vec![]);
                self.lay(cx);
            }
            Msg::Cols(m) => {
                if self.run.stage == Stage::Ask {
                    self.cols.update(m, cx);
                    self.lead(cx);
                }
            }
            Msg::Go(left, at, by, cross) => {
                let side = if left != cross { &self.cols.left } else { &self.cols.right };
                let to = at.saturating_add_signed(by as isize).min(side.len().saturating_sub(1));
                if let Some(i) = side.get(to) {
                    cx.focus(format!("{}-{i}", if left != cross { "left" } else { "right" }));
                }
            }
            Msg::English => self.english = true,
            Msg::Check => {
                if self.run.stage == Stage::Ask && self.cols.all_joined() {
                    self.check(cx);
                }
            }
            Msg::Next => {
                let pairs = self.sheets.iter().map(Vec::len).sum::<usize>();
                let sum = json!({ "mode": self.mode.name(), "items": pairs, "right": self.right, "misses": self.missed.len() });
                if !self.run.next(cx, sum) {
                    self.lay(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => {
                let one = |label: &'static str, m: Mode| (label.into(), self.mode == m, Msg::Mode(m));
                let lead = match self.mode {
                    Mode::Meanings => "Characters on the left, meanings on the right. Join each word with its meaning.",
                    Mode::Zhuyin => "Characters on the left, zhuyin on the right. Join each word with its zhuyin.",
                    Mode::Answers => "Questions on the left, answers on the right. Join each question with its answer.",
                };
                start(lead, Msg::Start)
                    .mark(vx, "連", "ㄌㄧㄢˊ", "connect")
                    .kid(choice(
                        "What to join",
                        vec![one("Meanings", Mode::Meanings), one("Zhuyin", Mode::Zhuyin), one("Answers", Mode::Answers)],
                    ))
                    .view()
            }
            Stage::Done => self.end(vx),
            s => self.page(vx, s == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "matching",
            Stage::Told => "checked",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            mode: self.mode,
            run: self.run.clone(),
            sheets: self.sheets.clone(),
            cols: self.cols.clone(),
            english: self.english,
            right: self.right,
            missed: self.missed.clone()
        })
    }
}

impl App {
    fn page(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let (ask, names) = match self.mode {
            Mode::Meanings => ("Join each word with its meaning", ("Words", "Meanings")),
            Mode::Zhuyin => ("Join each word with its zhuyin", ("Words", "Zhuyin")),
            Mode::Answers => ("Join each question with its answer", ("Questions", "Answers")),
        };
        let cols = self.cols.view(!told, names, |left, i| self.side(vx, left, i, told), Msg::Cols);
        let body = div()
            .class("scene top")
            .class_if(self.mode == Mode::Answers, "qa")
            .kid(h2(ask).class("ask"))
            .kid(div().class("wide").id("columns").kid(self.dress(cols, told)));
        screen::scene(self.run.strip(), body, if told { self.verdict() } else { self.help() })
    }

    /// Adds number keys and arrow keys to the items, and after the check the lines that would
    /// have been right.
    fn dress(&self, mut cols: Node<Msg>, told: bool) -> Node<Msg> {
        let active = !self.cols.held.is_some_and(|(left, _)| left);
        let Node::El(root) = &mut cols else { return cols };
        for (k, part) in root.kids.iter_mut().enumerate() {
            let Node::El(part) = part else { continue };
            if k == 1 {
                if told {
                    let wrong = self.cols.left.iter().filter(|i| self.cols.partner(true, **i) != Some(**i));
                    part.kids.extend(wrong.filter_map(|i| self.fixed(*i)));
                }
                continue;
            }
            let left = k == 0;
            let order = if left { &self.cols.left } else { &self.cols.right };
            for (at, item) in part.kids.iter_mut().enumerate() {
                let Node::El(e) = item else { continue };
                if order.get(at).is_some_and(|i| self.cols.partner(left, *i).is_some()) {
                    e.class.push_str(" joined");
                }
                if told {
                    continue;
                }
                if left == active {
                    let key = (at + 1).to_string();
                    e.kids.push(span().class("n").hidden_from_readers().text(key.clone()));
                    e.attrs.push(("data-hotkey", key.into()));
                }
                let go = move |e: &Event| match e.key.as_str() {
                    "ArrowUp" => Some(Msg::Go(left, at, -1, false)),
                    "ArrowDown" => Some(Msg::Go(left, at, 1, false)),
                    "ArrowLeft" if !left => Some(Msg::Go(left, at, 0, true)),
                    "ArrowRight" if left => Some(Msg::Go(left, at, 0, true)),
                    _ => None,
                };
                e.on.push((On::Key, Handler::Call(Rc::new(go))));
            }
        }
        cols
    }

    /// The right line for an item, in the same shape as the lines of the learner.
    fn fixed(&self, i: usize) -> Option<Node<Msg>> {
        let n = self.cols.left.len() as f32;
        let y = |v: &[usize]| v.iter().position(|x| *x == i).map(|k| (k as f32 + 0.5) / n * 100.0);
        let (a, b) = (y(&self.cols.left)?, y(&self.cols.right)?);
        Some(sv("path").class("okc fix").attr("d", format!("M0 {a:.1}C50 {a:.1} 50 {b:.1} 100 {b:.1}")).key(format!("fix{i}")))
    }

    fn side(&self, vx: &Vx, left: bool, i: usize, told: bool) -> Side {
        let mark = told.then(|| self.cols.partner(left, i) == Some(i));
        let Some(p) = self.sheet().get(i) else { return Side { name: "".into(), node: empty(), mark } };
        let (name, node) = match (self.mode, left) {
            (Mode::Answers, _) => {
                let Some(q) = self.question(&p.id) else { return Side { name: "".into(), node: empty(), mark } };
                let (t, en) = if left { (&q.q, &q.q_en) } else { (&q.show, &q.show_en) };
                let shown = told || self.english;
                let name = if shown { format!("{}. {en}", ts_kit::packs::text(t)) } else { ts_kit::packs::text(t) };
                (name, span().kid(zh::line(t).plain().view(vx)).kid(when(shown, || small(en.clone()).style("display:block"))))
            }
            (Mode::Meanings, true) => {
                let wrong = mark == Some(false);
                let name = if wrong { format!("{}, {}", p.w, p.en) } else { p.w.clone() };
                (name, span().kid(zh::chars(&p.w, &p.syl(), vx.ruby).zh()).kid(when(wrong, || small(p.en.clone()).style("display:block"))))
            }
            (Mode::Meanings, false) => (p.en.clone(), span().text(p.en.clone())),
            (Mode::Zhuyin, true) if told => (
                format!("{}, {}", p.w, p.en),
                span().kid(zh::chars(&p.w, &p.syl(), Ruby::Zhuyin).zh()).kid(small(p.en.clone()).style("display:block")),
            ),
            (Mode::Zhuyin, true) => (p.w.clone(), zh::chars(&p.w, &[], Ruby::None).zh()),
            (Mode::Zhuyin, false) => (p.zy.clone(), span().class("zy-text").attr("lang", "zh-Hant-TW").text(p.zy.clone())),
        };
        Side { name: name.into(), node, mark }
    }

    fn help(&self) -> Node<Msg> {
        let ready = self.cols.all_joined();
        let note = match (ready, self.cols.held) {
            (true, _) => "Every item has a line.",
            (_, Some((true, _))) => "Now press its partner on the right.",
            (_, Some((false, _))) => "Now press its partner on the left.",
            _ => "Press an item, then its partner.",
        };
        let mut more = Vec::new();
        if self.mode == Mode::Answers {
            more.push(btn("Show the English").class("btn").id("english").hotkey("e").disabled(self.english).on_click(Msg::English));
        }
        more.push(btn("Check").class("go").id("check").hotkey("Enter").disabled(!ready).on_click(Msg::Check));
        dock(note, more)
    }

    fn verdict(&self) -> Node<Msg> {
        let n = self.cols.left.len();
        let good = self.cols.left.iter().filter(|i| self.cols.partner(true, **i) == Some(**i)).count();
        let v = if good == n {
            verdict(true, format!("All {n} pairs right"))
        } else {
            verdict(false, format!("{good} of {n} pairs right")).text("Your wrong lines are dotted. The solid green lines are right.")
        };
        v.next(if self.run.is_last() { "See the result" } else { "Next sheet" }, Msg::Next).view()
    }

    fn end(&self, vx: &Vx) -> Node<Msg> {
        let n = self.right + self.missed.len();
        let rows = self.missed.iter().map(|p| match self.question(&p.id) {
            Some(q) if self.mode == Mode::Answers => div()
                .class("grow")
                .kid(div().kid(zh::line(&q.q).view(vx).class("small")).kid(small(q.q_en.clone()).style("display:block")))
                .kid(div().kid(zh::line(&q.show).view(vx).class("small")).kid(small(q.show_en.clone()).style("display:block"))),
            _ => screen::word_row(vx, &p.w, &p.en),
        });
        end(&self.run, Msg::Start)
            .score(format!("{} of {n} pairs right", self.right))
            .share(self.right as f32 / n.max(1) as f32)
            .review("Look at these again", rows.collect())
            .view()
    }
}

/// One item as the kit's columns want it.
type Side = ts_kit::columns::Side<Msg>;

ts_kit::applet!(App);
