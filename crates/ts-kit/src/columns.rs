//! Two columns whose items are joined with lines: press one item on each side, or drag an
//! item onto its partner.

use ts_core::prelude::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Columns {
    /// Order shown on the left and on the right, as item numbers.
    pub left: Vec<usize>,
    pub right: Vec<usize>,
    /// Pairs the learner made: left item, right item.
    pub pairs: Vec<(usize, usize)>,
    /// The item pressed first: true for the left side.
    pub held: Option<(bool, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnsMsg {
    Press(bool, usize),
    Join(usize, usize),
}

/// How one item looks. `mark` is set after checking.
pub struct Side<M> {
    pub name: Str,
    pub node: Node<M>,
    pub mark: Option<bool>,
}

impl Columns {
    pub fn new(left: Vec<usize>, right: Vec<usize>) -> Columns {
        Columns { left, right, pairs: vec![], held: None }
    }
    pub fn all_joined(&self) -> bool {
        self.pairs.len() == self.left.len().min(self.right.len())
    }
    pub fn partner(&self, left: bool, i: usize) -> Option<usize> {
        self.pairs.iter().find(|(a, b)| if left { *a == i } else { *b == i }).map(|(a, b)| if left { *b } else { *a })
    }
    /// Returns the pair that was joined, if one was.
    pub fn update<M: 'static>(&mut self, m: ColumnsMsg, cx: &mut Cx<M>) -> Option<(usize, usize)> {
        let (a, b) = match m {
            ColumnsMsg::Join(a, b) => (a, b),
            ColumnsMsg::Press(side, i) => match self.held {
                Some((s, j)) if s != side => {
                    if side {
                        (i, j)
                    } else {
                        (j, i)
                    }
                }
                Some((s, j)) if s == side && j == i => {
                    self.held = None;
                    cx.sfx(Sfx::Tap);
                    return None;
                }
                _ => {
                    self.held = Some((side, i));
                    cx.sfx(Sfx::Pick);
                    return None;
                }
            },
        };
        self.held = None;
        self.pairs.retain(|(x, y)| *x != a && *y != b);
        self.pairs.push((a, b));
        cx.sfx(Sfx::Drop);
        Some((a, b))
    }
    pub fn part(&mut self, left: usize) {
        self.pairs.retain(|(a, _)| *a != left);
    }

    pub fn view<M: Clone + 'static>(
        &self,
        open: bool,
        names: (&'static str, &'static str),
        side: impl Fn(bool, usize) -> Side<M>,
        wrap: impl Fn(ColumnsMsg) -> M + 'static,
    ) -> Node<M> {
        let wrap: Rc<dyn Fn(ColumnsMsg) -> M> = Rc::new(wrap);
        let item = |left: bool, i: usize| {
            let s = side(left, i);
            let joined = self.partner(left, i);
            let mut name = s.name.to_string();
            if let Some(j) = joined {
                name = format!("{name}. Joined to {}", side(!left, j).name);
            }
            if let Some(ok) = s.mark {
                name = format!("{name}. {}", if ok { "Right" } else { "Wrong" });
            }
            let id = format!("{}-{i}", if left { "left" } else { "right" });
            let mut n = button()
                .class("opt")
                .class(match s.mark {
                    Some(true) => "right",
                    Some(false) => "wrong",
                    None => "",
                })
                .id(id.clone())
                .aria(name)
                .pressed(self.held == Some((left, i)))
                .disabled(!open)
                .kid(s.node);
            if open {
                let w = wrap.clone();
                n = n.on_click(wrap(ColumnsMsg::Press(left, i))).drag(id.clone()).zone(id, move |e| {
                    let (from, j) = e.payload.split_once('-')?;
                    let j = j.parse().ok()?;
                    match (from == "left", left) {
                        (true, false) => Some(w(ColumnsMsg::Join(j, i))),
                        (false, true) => Some(w(ColumnsMsg::Join(i, j))),
                        _ => None,
                    }
                });
            }
            n
        };
        let rows = self.left.len().max(self.right.len()).max(1) as f32;
        let y = |list: &[usize], i: usize| list.iter().position(|x| *x == i).map(|k| (k as f32 + 0.5) / rows * 100.0);
        let wires = sv("svg").class("wires").attr("viewBox", "0 0 100 100").attr("preserveAspectRatio", "none").hidden_from_readers().kids(
            self.pairs.iter().filter_map(|(a, b)| {
                let (ya, yb) = (y(&self.left, *a)?, y(&self.right, *b)?);
                let tint = match side(true, *a).mark {
                    Some(true) => "okc",
                    Some(false) => "badc",
                    None => "",
                };
                Some(sv("path").class(tint).attr("d", format!("M0 {ya:.1}C50 {ya:.1} 50 {yb:.1} 100 {yb:.1}")).key(format!("w{a}-{b}")))
            }),
        );
        div()
            .class("columns")
            .kid(div().class("side").role("group").aria(names.0).kids(self.left.iter().map(|i| item(true, *i))))
            .kid(wires)
            .kid(div().class("side").role("group").aria(names.1).kids(self.right.iter().map(|i| item(false, *i))))
    }
}
