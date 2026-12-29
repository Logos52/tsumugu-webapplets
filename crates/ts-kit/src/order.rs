use ts_core::prelude::*;
use ts_packs::Sentence;

pub const CSS: &str = include_str!("sentence.css");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    pub first: usize,
    pub then: usize,
    pub rule: Option<Role>,
    pub text: String,
}

fn accepted(s: &Sentence) -> impl Iterator<Item = Vec<usize>> + '_ {
    std::iter::once((0..s.words().len()).collect()).chain(s.orders.iter().cloned())
}

pub fn in_order(s: &Sentence, order: &[usize]) -> Vec<Tok> {
    let words = s.words();
    order.iter().filter_map(|i| words.get(*i).copied()).chain(s.t.last()).cloned().collect()
}

pub fn is_right(s: &Sentence, laid: &[usize]) -> bool {
    let words = s.words();
    let row: Option<Vec<String>> = laid.iter().map(|i| Some(words.get(*i)?.w.clone())).collect();
    row.is_some_and(|row| s.accepts(&row))
}

pub fn why(s: &Sentence, laid: &[usize]) -> Option<Reason> {
    if is_right(s, laid) {
        return None;
    }
    let words = s.words();
    let alone = |i: usize| words.iter().filter(|t| t.w == words[i].w).count() == 1;
    let all: Vec<Vec<usize>> = accepted(s).collect();
    let place = |order: &[usize], i: usize| order.iter().position(|x| *x == i);
    let small = |i: usize| matches!(words[i].r, Some(Role::Particle | Role::Marker));
    let mut found: Vec<(bool, bool, usize, usize, usize)> = vec![];
    for (at, first) in laid.iter().enumerate() {
        for (before, then) in laid[..at].iter().enumerate() {
            let always = all.iter().all(|o| place(o, *first) < place(o, *then));
            if always && [*first, *then].into_iter().all(|i| i < words.len() && alone(i)) {
                let rule = matches!(words[*first].r, Some(Role::Time | Role::Place | Role::Manner)) && words[*then].r == Some(Role::Verb);
                found.push((!rule, small(*first) || small(*then), first.abs_diff(*then), before, at));
            }
        }
    }
    let (plain, _, _, then, first) = found.into_iter().min()?;
    let (first, then) = (laid[first], laid[then]);
    let (a, b) = (&words[first].w, &words[then].w);
    let rule = words[first].r.filter(|_| !plain);
    let text = match rule {
        Some(r) => format!("The {} goes before the verb: {a} before {b}.", r.label()),
        None => format!("{a} goes before {b}."),
    };
    Some(Reason { first, then, rule, text })
}

pub fn kept(laid: &[usize], right: &[usize]) -> Vec<bool> {
    let place: Vec<usize> = laid.iter().map(|x| right.iter().position(|r| r == x).unwrap_or(usize::MAX)).collect();
    let mut best: Vec<(usize, Option<usize>)> = vec![];
    for (i, p) in place.iter().enumerate() {
        let before = (0..i).filter(|j| place[*j] < *p).max_by_key(|j| (best[*j].0, std::cmp::Reverse(*j)));
        best.push((before.map_or(1, |j| best[j].0 + 1), before));
    }
    let mut out = vec![false; laid.len()];
    let mut at = (0..laid.len()).max_by_key(|i| (best[*i].0, std::cmp::Reverse(*i)));
    while let Some(i) = at {
        out[i] = true;
        at = best[i].1;
    }
    out
}

pub fn nth(n: usize) -> &'static str {
    ["first", "second", "third", "fourth", "fifth", "sixth"].get(n).copied().unwrap_or("later")
}

pub fn nearest(s: &Sentence, laid: &[usize]) -> Vec<usize> {
    let words = s.words();
    let text = |i: usize| words.get(i).map_or("", |t| t.w.as_str());
    let kept = |order: &[usize]| {
        let mut row = vec![0; laid.len() + 1];
        for i in order {
            let mut corner = 0;
            for (n, j) in laid.iter().enumerate() {
                let up = row[n + 1];
                row[n + 1] = if text(*i) == text(*j) { corner + 1 } else { up.max(row[n]) };
                corner = up;
            }
        }
        row[laid.len()]
    };
    let object_first = |order: &[usize]| {
        let first = |r: Role| order.iter().position(|i| words[*i].r == Some(r));
        first(Role::Object).zip(first(Role::Verb)).is_some_and(|(object, verb)| object < verb)
    };
    let plain = accepted(s).next().is_some_and(|o| !object_first(&o));
    let mut best: Vec<usize> = vec![];
    let mut most = None;
    for o in accepted(s) {
        let same: usize = kept(&o);
        let odd = plain && object_first(&o) && same < words.len();
        let n = same.saturating_sub(usize::from(odd));
        if most.is_none_or(|m| n > m) {
            (best, most) = (o, Some(n));
        }
    }
    let mut tiles: Vec<usize> = laid.iter().copied().chain((0..words.len()).filter(|i| !laid.contains(i))).collect();
    let mut take = |i: usize| tiles.iter().position(|j| text(*j) == text(i)).map_or(i, |at| tiles.remove(at));
    best.into_iter().map(&mut take).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sentence(words: &[(&str, Role)], orders: &[&[usize]]) -> Sentence {
        let t = words.iter().map(|(w, r)| Tok { w: (*w).into(), r: Some(*r), ..Tok::default() }).collect();
        Sentence { t, orders: orders.iter().map(|o| o.to_vec()).collect(), ..Sentence::default() }
    }

    fn home() -> Sentence {
        use Role::{Marker, Place, Subject, Time, Verb};
        sentence(&[("我", Subject), ("明天", Time), ("在", Marker), ("家", Place), ("休息", Verb)], &[&[1, 0, 2, 3, 4]])
    }

    #[test]
    fn the_rule_comes_first() {
        let s = home();
        assert!(is_right(&s, &[0, 1, 2, 3, 4]) && is_right(&s, &[1, 0, 2, 3, 4]));
        assert_eq!(why(&s, &[1, 0, 2, 3, 4]), None);
        let of = |laid: &[usize]| why(&s, laid).map(|r| (r.rule, r.text));
        assert_eq!(of(&[0, 4, 1, 2, 3]), Some((Some(Role::Place), "The place goes before the verb: 家 before 休息.".into())));
        assert_eq!(of(&[0, 2, 3, 4, 1]), Some((Some(Role::Time), "The time goes before the verb: 明天 before 休息.".into())));
        assert_eq!(of(&[0, 1, 3, 2, 4]), Some((None, "在 goes before 家.".into())));
    }

    #[test]
    fn a_reason_names_a_particle_only_when_nothing_else_is_wrong() {
        use Role::{Object, Particle, Subject, Verb};
        let s = sentence(&[("他", Subject), ("打開", Verb), ("了", Particle), ("禮物", Object)], &[]);
        assert_eq!(why(&s, &[0, 3, 1, 2]).unwrap().text, "打開 goes before 禮物.");
        assert_eq!(why(&s, &[0, 2, 1, 3]).unwrap().text, "打開 goes before 了.");
    }

    #[test]
    fn the_plain_order_is_the_model_and_not_one_with_the_object_in_front() {
        use Role::{Measure, Number, Object, Subject, Verb};
        let words = [("你", Subject), ("要", Verb), ("幾", Number), ("杯", Measure), ("咖啡", Object)];
        let s = sentence(&words, &[&[4, 0, 1, 2, 3], &[0, 4, 1, 2, 3]]);
        assert_eq!(nearest(&s, &[2, 4, 0, 1, 3]), [0, 1, 2, 3, 4]);
        assert_eq!(nearest(&s, &[4, 0, 1, 2, 3]), [4, 0, 1, 2, 3], "a right answer stays as it is");
    }

    #[test]
    fn the_nearest_order_keeps_what_was_right() {
        let s = home();
        assert_eq!(nearest(&s, &[1, 0, 4, 2, 3]), [1, 0, 2, 3, 4]);
        assert_eq!(nearest(&s, &[0, 4, 1, 2, 3]), [0, 1, 2, 3, 4]);
        use Role::{Object, Verb};
        let twice = sentence(&[("看", Verb), ("一", Role::Number), ("看", Verb), ("書", Object)], &[]);
        assert_eq!(nearest(&twice, &[2, 1, 3, 0]), [2, 1, 0, 3]);
        assert_eq!(nearest(&twice, &[2]), [2, 1, 0, 3], "an unfinished row uses each tile once");
    }

    #[test]
    fn a_word_that_is_not_in_the_sentence_is_wrong() {
        let s = home();
        for laid in [&[0, 5, 1, 2, 3, 4][..], &[0, 1, 2, 3, 4, 7], &[0, 1, 2, 3], &[]] {
            assert!(!is_right(&s, laid), "{laid:?}");
        }
        assert_eq!(nearest(&s, &[0, 5, 1, 2, 3, 4]), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn one_sentence_that_was_moved_counts_as_one_mistake() {
        assert_eq!(kept(&[0, 1, 2, 3], &[0, 1, 2, 3]), [true; 4]);
        assert_eq!(kept(&[1, 2, 3, 0], &[0, 1, 2, 3]), [true, true, true, false]);
        assert_eq!(kept(&[3, 0, 1, 2], &[0, 1, 2, 3]), [false, true, true, true]);
        assert_eq!(kept(&[3, 2, 1, 0], &[0, 1, 2, 3]).iter().filter(|k| **k).count(), 1);
        assert_eq!(kept(&[1, 2, 3, 0], &[1, 2, 3, 0]), [true; 4]);
    }
}
