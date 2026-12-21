//! Gaps in a text, filled from a bank of words that all gaps share.
//!
//! One gap is active. A tap on a word puts it into the active gap, and the next empty gap
//! becomes active. Words can also be dragged into any gap.

use crate::tiles::Face;
use ts_core::prelude::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Gaps {
    /// For each gap, the word of the bank in it.
    pub fill: Vec<Option<usize>>,
    /// Words of the bank in the order shown.
    pub bank: Vec<usize>,
    /// Words that can be used more than once.
    #[serde(default)]
    pub many: Vec<usize>,
    pub active: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapsMsg {
    /// Makes a gap active. A full gap gives its word back.
    Gap(usize),
    /// Puts a word into the active gap.
    Word(usize),
    /// Puts a word into this gap.
    Put(usize, usize),
    /// Takes a word out of its gap.
    Out(usize),
}

impl Gaps {
    pub fn new(gaps: usize, bank: Vec<usize>) -> Gaps {
        Gaps { fill: vec![None; gaps], bank, many: vec![], active: 0 }
    }
    pub fn is_full(&self) -> bool {
        self.fill.iter().all(Option::is_some)
    }
    /// True when the word is in a gap and cannot be used again.
    pub fn used(&self, word: usize) -> bool {
        !self.many.contains(&word) && self.fill.contains(&Some(word))
    }
    fn fill_active(&mut self, word: usize) -> bool {
        if self.active >= self.fill.len() || self.used(word) {
            return false;
        }
        self.fill[self.active] = Some(word);
        self.go_on();
        true
    }

    fn drop_on(&mut self, gap: usize, word: usize) -> bool {
        if gap >= self.fill.len() {
            return false;
        }
        if !self.many.contains(&word) {
            self.fill.iter_mut().filter(|f| **f == Some(word)).for_each(|f| *f = None);
        }
        self.fill[gap] = Some(word);
        self.active = gap;
        self.go_on();
        true
    }

    fn go_on(&mut self) {
        let n = self.fill.len();
        if let Some(i) = (0..n).map(|k| (self.active + k) % n.max(1)).find(|i| self.fill[*i].is_none()) {
            self.active = i;
        }
    }
    pub fn update<M: 'static>(&mut self, m: GapsMsg, cx: &mut Cx<M>) {
        match m {
            GapsMsg::Gap(g) if g < self.fill.len() => {
                self.active = g;
                if self.fill[g].take().is_some() {
                    cx.sfx(Sfx::Pick);
                } else {
                    cx.sfx(Sfx::Tap);
                }
            }
            GapsMsg::Word(w) => {
                if self.fill_active(w) {
                    cx.sfx(Sfx::Drop);
                    let next = self.bank.iter().copied().find(|b| !self.used(*b));
                    if let (true, Some(n)) = (self.used(w), next) {
                        cx.focus(format!("word-{n}"));
                    }
                }
            }
            GapsMsg::Put(g, w) if self.drop_on(g, w) => {
                cx.sfx(Sfx::Drop);
            }
            GapsMsg::Out(w) => {
                self.fill.iter_mut().filter(|f| **f == Some(w)).for_each(|f| *f = None);
                self.go_on();
                cx.sfx(Sfx::Pick);
            }
            _ => {}
        }
    }

    /// One gap, to place inside the text. `face` shows the word in it; its mark tells whether
    /// it is right. `name` says which gap it is, for example "Gap 2".
    pub fn gap<M: Clone + 'static>(
        &self,
        g: usize,
        name: &str,
        open: bool,
        face: impl Fn(usize) -> Face<M>,
        wrap: impl Fn(GapsMsg) -> M + Clone + 'static,
    ) -> Node<M> {
        let word = self.fill.get(g).copied().flatten();
        let now = open && self.active == g;
        let mut n = button().class("slot").class_if(word.is_some(), "full").class_if(now, "now").id(format!("gap-{g}"));
        n = match word.map(&face) {
            Some(f) => n
                .class(match f.mark {
                    Some(true) => "hit",
                    Some(false) => "miss",
                    None => "",
                })
                .aria(format!(
                    "{name}: {}{}",
                    f.name,
                    match f.mark {
                        Some(true) => ". Right",
                        Some(false) => ". Wrong",
                        None => "",
                    }
                ))
                .kid(f.node),
            None => n.aria(format!("{name}, empty{}", if now { ", next to fill" } else { "" })),
        };
        if !open {
            return n.disabled(true);
        }
        if let Some(i) = word {
            n = n.drag(i.to_string());
        }
        let w = wrap.clone();
        n.class("zone")
            .zone(format!("gap-{g}"), move |e| e.payload.parse().ok().map(|i| w(GapsMsg::Put(g, i))))
            .on_click(wrap(GapsMsg::Gap(g)))
    }

    /// The bank. Used words leave an empty place.
    pub fn bank_view<M: Clone + 'static>(
        &self,
        open: bool,
        face: impl Fn(usize) -> Face<M>,
        wrap: impl Fn(GapsMsg) -> M + Clone + 'static,
    ) -> Node<M> {
        let w = wrap.clone();
        let mut bank = div().class("bank").role("group").aria("Words to use").id("bank");
        if open {
            bank = bank.class("zone").zone("bank", move |e| e.payload.parse().ok().map(|i| w(GapsMsg::Out(i))));
        }
        bank.kids(self.bank.iter().enumerate().map(|(k, i)| {
            let f = face(*i);
            if self.used(*i) {
                return span().class("tile used").key(format!("u{i}")).hidden_from_readers().kid(f.node);
            }
            let n = button().class("tile").id(format!("word-{i}")).key(format!("t{i}")).aria(f.name).kid(f.node);
            if open {
                n.drag(i.to_string()).attr_if(k < 9, "data-hotkey", (k + 1).to_string()).on_click(wrap(GapsMsg::Word(*i)))
            } else {
                n.class("still").disabled(true)
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_that_is_not_reusable_sits_in_at_most_one_gap() {
        for gaps in 1..5 {
            for words in 2..6 {
                let mut board = Gaps::new(gaps, (0..words).collect());
                for step in 0..24 {
                    match step % 4 {
                        0 => {
                            board.fill_active(step % words);
                        }
                        1 => {
                            board.drop_on(step % gaps, (step + 1) % words);
                        }
                        2 => {
                            let g = step % gaps;
                            if g < board.fill.len() {
                                board.active = g;
                                board.fill[g] = None;
                            }
                        }
                        _ => {
                            let word = step % words;
                            for slot in &mut board.fill {
                                if *slot == Some(word) {
                                    *slot = None;
                                }
                            }
                        }
                    }
                    let mut seen = vec![0; words];
                    for word in board.fill.iter().flatten() {
                        seen[*word] += 1;
                        assert_eq!(seen[*word], 1, "{:?}", board.fill);
                    }
                    assert!(board.active < board.fill.len());
                }
            }
        }
    }
}
