use ts_kit::brushwork;
use ts_kit::ink::brush::along;
use ts_kit::ink::geom;
use ts_kit::ink::grid::GridKind;
use ts_kit::ink::soak::Paper;
use ts_kit::lang::script::is_han;
use ts_kit::lang::script::simplified_only;
use ts_kit::pad::{Fetched, SIDE, full, grid};
use ts_kit::prelude::*;

const DOTS: usize = 320;
const CHARS: usize = 12;
const KEEP: usize = 30;
const FRAME: f64 = 1000.0 / 60.0;

pub type Line = Vec<[i16; 3]>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Thin,
    #[default]
    Medium,
    Thick,
}

impl Size {
    fn units(self) -> f32 {
        match self {
            Size::Thin => 52.0,
            Size::Medium => 82.0,
            Size::Thick => 122.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    pub soaks: bool,
    pub size: Size,
    pub behind: Option<String>,
    pub own: String,
    pub lines: Vec<Line>,
}

pub struct App {
    pub sheet: Sheet,
    pub chars: Vec<Target>,
    pub thrown: Vec<Line>,
    pad: Pad,
    shapes: Vec<Rc<[Pt]>>,
    pub paper: Paper,
    before: Vec<Vec<u8>>,
    laid: usize,
    dots: Rc<Vec<u8>>,
    last: f64,
    glyphs: Glyphs,
    lost: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Pad(PadMsg),
    Soaks(bool),
    Size(Size),
    Behind(String),
    Own(String),
    Strokes(Fetched),
    Undo,
    New,
}

fn short(trail: &[(Pt, f32)]) -> Line {
    let whole = |(p, r): &(Pt, f32)| [p[0].round() as i16, p[1].round() as i16, (r * 8.0).round() as i16];
    let mut out: Line = vec![];
    let mut kept: Option<(Pt, f32)> = None;
    for (i, t) in trail.iter().enumerate() {
        let far = kept.is_none_or(|k| geom::distance(k.0, t.0) >= 9.0 || (k.1 - t.1).abs() >= 2.0);
        if far || i + 1 == trail.len() {
            out.push(whole(t));
            kept = Some(*t);
        }
    }
    out
}

fn trail(line: &[[i16; 3]]) -> Vec<(Pt, f32)> {
    line.iter().map(|p| ([f32::from(p[0]), f32::from(p[1])], f32::from(p[2]) / 8.0)).collect()
}

impl App {
    fn style(&mut self) {
        self.pad.style = brushwork::style(self.sheet.size.units());
        if self.sheet.soaks {
            self.pad.style.lift = 0.0;
        }
        self.pad.unseen = self.sheet.soaks;
    }
    fn water(&self, r: f32) -> f32 {
        0.45 + 0.65 * (r / self.sheet.size.units() * 1.4).clamp(0.0, 1.0)
    }
    fn lay(&mut self, trail: &[(Pt, f32)]) {
        for w in trail.windows(2) {
            let n = (geom::distance(w[0].0, w[1].0) / 6.0).ceil().max(1.0);
            for i in 0..n as usize {
                let k = i as f32 / n;
                let r = w[0].1 + (w[1].1 - w[0].1) * k;
                self.paper.lay(geom::lerp(w[0].0, w[1].0, k), r, self.water(r));
            }
        }
        if let Some((p, r)) = trail.last() {
            self.paper.lay(*p, *r, self.water(*r));
        }
    }
    fn show(&mut self) {
        self.dots = Rc::new(self.paper.dots());
    }
    fn again(&mut self, cx: &Cx<Msg>) {
        self.shapes = self.sheet.lines.iter().map(|l| along(&trail(l)).into()).collect();
        self.before.clear();
        self.paper.clear();
        self.last = cx.now;
        if self.sheet.soaks {
            let lines = self.sheet.lines.clone();
            lines.iter().for_each(|l| self.lay(&trail(l)));
            self.settle(cx.still);
        }
        self.show();
    }
    fn settle(&mut self, at_once: bool) {
        for _ in 0..if at_once { 600 } else { 0 } {
            if !self.paper.is_wet() {
                break;
            }
            self.paper.step();
        }
    }

    fn draw(&mut self, m: PadMsg, cx: &mut Cx<Msg>) {
        let was = self.pad.is_drawing();
        let drawn = self.pad.update(m, cx);
        let soaks = self.sheet.soaks;
        if soaks && !was && self.pad.is_drawing() {
            self.before.push(self.paper.keep());
            if self.before.len() > KEEP {
                self.before.remove(0);
            }
            (self.laid, self.last) = (0, cx.now);
        }
        if soaks && self.pad.is_drawing() {
            let now = self.pad.trail();
            self.lay(&now[self.laid.saturating_sub(3).min(now.len())..]);
            self.laid = now.len();
            self.show();
        }
        if drawn.is_some() {
            let Some(d) = self.pad.strokes.pop() else { return };
            let line = short(&d.trail);
            self.shapes.push(along(&trail(&line)).into());
            self.sheet.lines.push(line);
            self.thrown.clear();
            if self.sheet.lines.len() > KEEP {
                self.sheet.lines.remove(0);
            }
            if soaks {
                self.settle(cx.still);
                self.show();
            }
        } else if soaks && was && !self.pad.is_drawing() {
            if let Some(b) = self.before.pop() {
                self.paper.back(&b);
            }
            self.show();
        }
    }

    fn undo(&mut self, cx: &mut Cx<Msg>) {
        if self.sheet.lines.is_empty() {
            self.sheet.lines = std::mem::take(&mut self.thrown);
            self.again(cx);
            return;
        }
        self.sheet.lines.pop();
        self.shapes.pop();
        match self.before.pop() {
            Some(b) if self.sheet.soaks => {
                self.paper.back(&b);
                self.show();
            }
            _ => self.again(cx),
        }
    }

    fn typed(&self) -> Option<String> {
        let c = self.sheet.own.chars().rev().find(|c| is_han(*c))?.to_string();
        simplified_only(&c).is_empty().then_some(c)
    }
    fn load(&mut self, cx: &mut Cx<Msg>) {
        if let Some(c) = self.sheet.behind.clone() {
            self.lost = !self.glyphs.exists(&c);
            if !self.lost {
                self.glyphs.want(&c, cx, Msg::Strokes);
            }
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 92,
        slug: "brush-canvas",
        title: "Write with a brush",
        how: "Write whatever you like. Move slowly for a thick line and fast for a thin one, or press harder with a pen. Choose the paper and the brush, and put a character behind the sheet to write over it.",
        packs: &["book1", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "inked", "error"],
        keys: &[Keys::Pen],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/paper.css"), include_str!("style.css"));

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let glyphs = Glyphs::new(&cx.env)?;
        let mut chars = glyphs.practice(&cx.env);
        chars.truncate(CHARS);
        let sheet = saved.and_then(|v| serde_json::from_value::<Sheet>(v).ok()).unwrap_or_default();
        let paper = Paper::new(DOTS, SIDE);
        let dots = Rc::new(vec![]);
        let mut app = App {
            sheet,
            chars,
            thrown: vec![],
            pad: brushwork::pad(),
            shapes: vec![],
            paper,
            before: vec![],
            laid: 0,
            dots,
            last: cx.now,
            glyphs,
            lost: false,
        };
        app.glyphs.gather(app.chars.iter().map(|t| t.c.as_str()), cx, Msg::Strokes);
        app.style();
        app.again(cx);
        app.load(cx);
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::From(n) => cx.words_from(n),
            Msg::Pad(m) => self.draw(m, cx),
            Msg::Soaks(yes) => {
                if yes != self.sheet.soaks {
                    self.sheet.soaks = yes;
                    self.style();
                    self.again(cx);
                }
            }
            Msg::Size(s) => {
                self.sheet.size = s;
                self.style();
            }
            Msg::Behind(c) => {
                self.sheet.behind = if self.sheet.behind.as_ref() == Some(&c) { None } else { Some(c) };
                self.load(cx);
            }
            Msg::Own(s) => {
                self.sheet.own = s;
                if let Some(c) = self.typed() {
                    self.sheet.behind = Some(c);
                    self.load(cx);
                }
            }
            Msg::Strokes(f) => {
                let c = f.c.clone();
                if self.glyphs.take(f).is_err() && self.sheet.behind.as_ref() == Some(&c) {
                    self.lost = true;
                }
            }
            Msg::Undo => self.undo(cx),
            Msg::New => {
                self.thrown = std::mem::take(&mut self.sheet.lines);
                self.again(cx);
                cx.focus("pad");
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        let mut under = grid(GridKind::Tian, 0.0, 0.0, SIDE);
        if let Some(g) = self.sheet.behind.as_ref().and_then(|c| self.glyphs.get(c)) {
            under.extend(g.all(full(), Ink::Line));
        }
        if self.sheet.soaks {
            under.push(Draw::Wash { dots: self.dots.clone(), n: DOTS as u32, at: [0.0, 0.0, SIDE, SIDE], ink: Ink::Fg, alpha: 1.0 });
        } else {
            under.extend(self.shapes.iter().map(|s| Draw::shape(s.clone(), Ink::Fg)));
        }
        let pad = self.pad.view(true, "Your sheet", under, vec![], Msg::Pad);
        let paper = |l: &'static str, yes: bool| (l.into(), self.sheet.soaks == yes, Msg::Soaks(yes));
        let size = |l: &'static str, s: Size| (l.into(), self.sheet.size == s, Msg::Size(s));
        let sets = div()
            .class("sets")
            .kid(choice("Paper", vec![paper("Smooth", false), paper("Soaks up the ink", true)]))
            .kid(choice("Brush", vec![size("Thin", Size::Thin), size("Medium", Size::Medium), size("Thick", Size::Thick)]))
            .kid(self.behind(vx))
            .kid(book::chooser(vx.env, Msg::From));
        let undo = btn("Undo").class("btn").id("undo").disabled(self.sheet.lines.is_empty() && self.thrown.is_empty()).on_click(Msg::Undo);
        let new = btn("New sheet").class("go").id("new").disabled(self.sheet.lines.is_empty()).on_click(Msg::New);
        div()
            .class("desk")
            .kid(div().class("maker").kid(div().class("easel").kid(pad)).kid(sets))
            .kid(screen::dock("Slow makes a thick line, fast a thin one.", vec![undo, new]))
    }

    fn state(&self) -> &'static str {
        if self.sheet.lines.is_empty() { "idle" } else { "inked" }
    }

    fn save(&self) -> Value {
        json!(self.sheet)
    }

    fn animating(&self) -> bool {
        self.sheet.soaks && (self.paper.is_wet() || self.pad.is_drawing())
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        if !self.sheet.soaks {
            return;
        }
        if let Some((p, r)) = self.pad.trail().last().copied() {
            self.paper.lay(p, r, self.water(r));
        }
        let steps = ((cx.now - self.last) / FRAME).round().clamp(1.0, 3.0) as usize;
        self.last = cx.now;
        (0..steps).for_each(|_| self.paper.step());
        self.show();
    }
}

impl App {
    fn behind(&self, vx: &Vx) -> Node<Msg> {
        let one = |t: &Target| {
            let en = vx.env.word(&t.word).map_or("", |w| &w.en);
            let name = if en.is_empty() || t.word != t.c { t.c.clone() } else { format!("{}, {en}", t.c) };
            let on = self.sheet.behind.as_ref() == Some(&t.c);
            btn("").zh().text(t.c.clone()).id(format!("c-{}", t.c)).pressed(on).aria(name).on_click(Msg::Behind(t.c.clone()))
        };
        let simple = !simplified_only(&self.sheet.own).is_empty();
        let note = if simple {
            "This one is Simplified. Type it in Traditional characters, as in Taiwan."
        } else {
            "The strokes of this character could not be loaded."
        };
        div()
            .class("set")
            .role("group")
            .aria("Write over a character")
            .kid(h3("Write over a character"))
            .kid(div().class("chars").kids(self.chars.iter().map(one)))
            .kid(
                field("Or type your own", self.sheet.own.clone())
                    .id("own")
                    .attr("lang", "zh-Hant-TW")
                    .attr("placeholder", "Or type your own")
                    .on_input(Msg::Own),
            )
            .kid(when(simple || self.lost, || p(note).class("badc").role("alert")))
    }
}

ts_kit::applet!(App);
