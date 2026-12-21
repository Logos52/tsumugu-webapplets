use crate::tiles::Face;
use ts_core::prelude::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bins {
    pub at: Vec<Option<usize>>,

    pub order: Vec<usize>,

    pub next: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinsMsg {
    Put(usize, usize),

    Next(usize),

    Choose(usize),

    Out(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub tile: usize,
    pub bin: usize,
}

pub struct Bin<M> {
    pub name: Str,
    pub head: Node<M>,

    pub tint: &'static str,
}

impl Bins {
    pub fn new(order: Vec<usize>) -> Bins {
        Bins { at: vec![None; order.len()], next: order.first().copied(), order }
    }
    pub fn waiting(&self) -> impl Iterator<Item = usize> + '_ {
        self.order.iter().copied().filter(|i| self.at.get(*i).is_some_and(Option::is_none))
    }
    pub fn all_placed(&self) -> bool {
        self.waiting().next().is_none()
    }

    pub fn inside(&self, bin: usize) -> impl Iterator<Item = usize> + '_ {
        self.order.iter().copied().filter(move |i| self.at.get(*i) == Some(&Some(bin)))
    }

    pub fn take_back(&mut self, tile: usize) {
        if let Some(a) = self.at.get_mut(tile) {
            *a = None;
            self.next = Some(tile);
        }
    }

    pub fn update<M: 'static>(&mut self, m: BinsMsg, cx: &mut Cx<M>) -> Option<Placed> {
        let (tile, bin) = match m {
            BinsMsg::Choose(i) => {
                if self.at.get(i) == Some(&None) {
                    self.next = Some(i);
                    cx.sfx(Sfx::Pick);
                    cx.focus(format!("tile-{i}"));
                } else if i < self.at.len() {
                    self.take_back(i);
                    cx.sfx(Sfx::Pick);
                    cx.focus(format!("tile-{i}"));
                }
                return None;
            }
            BinsMsg::Out(i) => {
                if self.at.get(i).is_some_and(Option::is_some) {
                    self.take_back(i);
                    cx.sfx(Sfx::Pick);
                }
                return None;
            }
            BinsMsg::Next(b) => (self.next.or_else(|| self.waiting().next())?, b),
            BinsMsg::Put(i, b) => (i, b),
        };
        if tile >= self.at.len() || self.at[tile] == Some(bin) {
            return None;
        }
        self.at[tile] = Some(bin);
        if self.next == Some(tile) || self.next.is_none() {
            let next = self.waiting().next();
            self.next = next;
        }
        cx.sfx(Sfx::Drop);
        Some(Placed { tile, bin })
    }

    pub fn view<M: Clone + 'static>(
        &self,
        open: bool,
        bins: Vec<Bin<M>>,
        face: impl Fn(usize) -> Face<M>,
        wrap: impl Fn(BinsMsg) -> M + 'static,
    ) -> Node<M> {
        let wrap: Rc<dyn Fn(BinsMsg) -> M> = Rc::new(wrap);
        let tile = |i: usize, small: bool| {
            let f = face(i);
            let now = open && self.next == Some(i) && !small;
            let name = match (f.mark, now) {
                (Some(true), _) => format!("{}. Right", f.name),
                (Some(false), _) => format!("{}. Wrong", f.name),
                (None, true) => format!("{}. Next to sort", f.name),
                _ => f.name.to_string(),
            };
            let n = button()
                .class("tile")
                .class_if(now, "now")
                .class(match f.mark {
                    Some(true) => "right",
                    Some(false) => "wrong",
                    None => "",
                })
                .id(format!("tile-{i}"))
                .key(format!("t{i}"))
                .aria(name)
                .kid(f.node);
            if open { n.drag(i.to_string()).on_click(wrap(BinsMsg::Choose(i))) } else { n.class("still").disabled(true) }
        };
        let room = div().class("bins").kids(bins.into_iter().enumerate().map(|(b, bin)| {
            let inside: Vec<usize> = self.inside(b).collect();
            let mut box_ = div().class("bin").class(bin.tint).id(format!("bin-{b}")).role("group").aria(bin.name.clone());
            let mut head = button().class("name").id(format!("into-{b}")).aria(format!("Put it into {}", bin.name)).kid(bin.head);
            if open {
                let w = wrap.clone();
                box_ = box_.class("zone").zone(format!("bin-{b}"), move |e| e.payload.parse().ok().map(|i| w(BinsMsg::Put(i, b))));
                head = head.attr_if(b < 9, "data-hotkey", (b + 1).to_string()).on_click(wrap(BinsMsg::Next(b)));
            } else {
                head = head.disabled(true);
            }
            box_.kid(head).kid(div().class("in").kids(inside.into_iter().map(|i| tile(i, true))))
        }));
        let mut bank = div().class("bank").role("group").aria("Still to sort").id("bank");
        if open {
            let w = wrap.clone();
            bank = bank.class("zone").zone("bank", move |e| e.payload.parse().ok().map(|i| w(BinsMsg::Out(i))));
        }
        div().class("col wide").attr("data-fly", "").kid(room).kid(bank.kids(self.waiting().map(|i| tile(i, false))))
    }
}
