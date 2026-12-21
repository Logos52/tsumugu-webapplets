use crate::feel;
use ts_core::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Right,

    Half,
    Wrong,
    Skip,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Idle,

    Ask,

    Told,
    Done,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub ids: Vec<String>,

    pub marks: Vec<Mark>,
    pub stage: Stage,

    pub streak: u32,
    pub best: u32,

    pub spent: f64,

    #[serde(skip)]
    shown: f64,
}

impl Run {
    pub fn start(ids: Vec<String>, now: f64) -> Run {
        Run { stage: if ids.is_empty() { Stage::Done } else { Stage::Ask }, ids, shown: now, ..Run::default() }
    }

    pub fn resume(&mut self, now: f64) {
        self.shown = now;
    }

    pub fn at(&self) -> usize {
        let judged = usize::from(self.stage == Stage::Told);
        (self.marks.len() - judged.min(self.marks.len())).min(self.ids.len().saturating_sub(1))
    }

    pub fn id(&self) -> &str {
        self.ids.get(self.at()).map_or("", String::as_str)
    }

    pub fn told(&self) -> Option<Mark> {
        if self.stage == Stage::Told { self.marks.last().copied() } else { None }
    }

    pub fn is_last(&self) -> bool {
        self.at() + 1 >= self.ids.len()
    }

    pub fn record(&mut self, mark: Mark, now: f64) -> f64 {
        let ms = (now - self.shown).max(0.0);
        self.spent += ms;
        self.marks.push(mark);
        self.stage = Stage::Told;
        match mark {
            Mark::Right => {
                self.streak += 1;
                self.best = self.best.max(self.streak);
            }
            Mark::Half | Mark::Wrong | Mark::Skip => self.streak = 0,
        }
        ms
    }

    pub fn advance(&mut self, now: f64) -> bool {
        if self.stage == Stage::Done {
            return true;
        }
        if self.marks.len() < self.ids.len() {
            self.stage = Stage::Ask;
            self.shown = now;
            false
        } else {
            self.stage = Stage::Done;
            true
        }
    }

    pub fn judge<M: 'static>(&mut self, cx: &mut Cx<M>, mark: Mark, at: &str) -> f64 {
        let ms = self.record(mark, cx.now);
        match mark {
            Mark::Right => feel::right(cx, at, self.streak),
            Mark::Half => feel::half(cx, at),
            Mark::Wrong => feel::wrong(cx, at),
            Mark::Skip => {}
        }
        ms
    }

    pub fn next<M: 'static>(&mut self, cx: &mut Cx<M>, extra: Value) -> bool {
        if self.stage == Stage::Done {
            return true;
        }
        if !self.advance(cx.now) {
            return false;
        }
        let mut sum = self.summary();
        if let (Some(a), Value::Object(b)) = (sum.as_object_mut(), extra) {
            a.extend(b);
        }
        cx.complete(sum);
        feel::finish(cx, self.share());
        true
    }

    pub fn again(&mut self, after: usize) {
        let id = self.id().to_string();
        let at = (self.marks.len() + after).min(self.ids.len());
        self.ids.insert(at, id);
    }

    pub fn count(&self, m: Mark) -> usize {
        self.marks.iter().filter(|x| **x == m).count()
    }

    pub fn share(&self) -> f32 {
        let n = self.marks.iter().filter(|m| **m != Mark::Skip).count();
        if n == 0 { 0.0 } else { (self.count(Mark::Right) as f32 + 0.5 * self.count(Mark::Half) as f32) / n as f32 }
    }

    pub fn missed(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for (id, m) in self.ids.iter().zip(&self.marks) {
            if *m != Mark::Right && !out.contains(&id.as_str()) {
                out.push(id);
            }
        }
        out
    }
    pub fn summary(&self) -> Value {
        json!({
            "items": self.marks.len(),
            "right": self.count(Mark::Right),
            "misses": self.count(Mark::Wrong),
            "bestStreak": self.best,
            "durationMs": self.spent.round(),
        })
    }

    pub fn strip<M>(&self) -> Node<M> {
        let n = self.ids.len();
        let mut right = self.count(Mark::Right);
        right += self.count(Mark::Half);
        let said = format!("{} of {n} answered, {right} right", self.marks.len());
        let marks = if n <= 20 {
            let here = if self.stage == Stage::Done { n } else { self.at() };
            span().class("marks").role("img").aria(said).kids((0..n).map(|i| {
                let mark = match self.marks.get(i) {
                    Some(Mark::Right) => "right",
                    Some(Mark::Half) => "half",
                    Some(Mark::Wrong) => "wrong",
                    Some(Mark::Skip) => "skip",
                    None => "",
                };
                el("i").class(mark).class_if(i == here, "at")
            }))
        } else {
            let part = self.marks.len() as f32 / n as f32;
            span()
                .class("marks")
                .kid(span().class("bar-time").role("img").aria(said).kid(el("i").style(format!("transform:scaleX({part:.3})"))))
        };
        div()
            .class("strip")
            .kid(span().class("count").text(format!("{} of {n}", self.at() + 1)))
            .kid(marks)
            .kid(span().class("streak").text(if self.streak >= 2 { format!("{} in a row", self.streak) } else { String::new() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(marks: &[Mark]) -> Run {
        Run { ids: (0..marks.len() + 1).map(|i| format!("w{i}")).collect(), marks: marks.to_vec(), stage: Stage::Ask, ..Run::default() }
    }

    #[test]
    fn the_item_on_the_screen() {
        let mut r = run(&[Mark::Right]);
        assert_eq!((r.at(), r.id(), r.told()), (1, "w1", None));
        r.marks.push(Mark::Wrong);
        r.stage = Stage::Told;
        assert_eq!((r.at(), r.id(), r.told()), (1, "w1", Some(Mark::Wrong)));
        assert!(r.is_last());
        r.again(3);
        assert_eq!(r.ids, ["w0", "w1", "w1"]);
        assert!(!r.is_last());
    }

    #[test]
    fn share_counts_hints_half_and_leaves_out_skips() {
        assert_eq!(run(&[Mark::Right, Mark::Half, Mark::Skip]).share(), 0.75);
        assert_eq!(run(&[]).share(), 0.0);
        assert_eq!(run(&[Mark::Wrong, Mark::Right]).missed(), ["w0"]);
    }

    #[test]
    fn an_empty_round_is_over_at_once() {
        let r = Run::start(vec![], 5.0);
        assert_eq!((r.stage, r.id(), r.at()), (Stage::Done, "", 0));
    }

    #[test]
    fn a_round_ends_after_one_mark_for_each_item() {
        for n in 1..6 {
            let ids: Vec<String> = (0..n).map(|i| format!("w{i}")).collect();
            let mut run = Run::start(ids, 0.0);
            for i in 0..n {
                assert_eq!(run.stage, Stage::Ask);
                let mark = [Mark::Right, Mark::Half, Mark::Wrong, Mark::Skip][i % 4];
                run.record(mark, 10.0 * i as f64);
                assert_eq!(run.stage, Stage::Told);
                assert_eq!(run.advance(20.0 * i as f64), i + 1 == n);
            }
            assert_eq!(run.stage, Stage::Done);
            assert!(run.advance(100.0));
            assert_eq!(run.marks.len(), n);
            assert!((0.0..=1.0).contains(&run.share()));
            assert!(run.best >= run.streak);
        }
    }
}
