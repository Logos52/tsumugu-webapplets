//! <https://github.com/open-spaced-repetition/awesome-fsrs/wiki/The-Algorithm#fsrs-6>.

use crate::rng::Rng;
use crate::{DAY_MS, MINUTE_MS};
use serde::{Deserialize, Serialize};

pub const DEFAULT_WEIGHTS: [f64; 21] = [
    0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835, 0.0614, 0.2629, 1.6483, 0.6014, 1.8729,
    0.5425, 0.0912, 0.0658, 0.1542,
];

const DEFAULT_RETENTION: f64 = 0.9;
const DEFAULT_MAX_DAYS: f64 = 36_500.0;
const S_MIN: f64 = 0.001;
const S_MAX: f64 = 36_500.0;

const WEIGHT_BOUNDS: [(f64, f64); 21] = [
    (S_MIN, 100.0),
    (S_MIN, 100.0),
    (S_MIN, 100.0),
    (S_MIN, 100.0),
    (1.0, 10.0),
    (0.001, 4.0),
    (0.001, 4.0),
    (0.001, 0.75),
    (0.0, 4.5),
    (0.0, 0.8),
    (0.001, 3.5),
    (0.001, 5.0),
    (0.001, 0.25),
    (0.001, 0.9),
    (0.0, 4.0),
    (0.0, 1.0),
    (1.0, 6.0),
    (0.0, 2.0),
    (0.0, 2.0),
    (0.01, 0.8),
    (0.1, 0.8),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rating {
    Again = 1,

    Hard = 2,

    Good = 3,

    Easy = 4,
}

impl Rating {
    pub const ALL: [Rating; 4] = [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy];

    fn grade(self) -> f64 {
        f64::from(self as u8)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    New,

    Learning,

    Review,

    Relearning,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub state: State,

    pub due: f64,

    pub last: f64,

    pub stability: f64,

    pub difficulty: f64,

    pub reps: u32,

    pub lapses: u32,

    pub step: u8,
}

impl Card {
    fn memory(&self) -> Option<(f64, f64)> {
        let usable = self.state != State::New
            && self.stability.is_finite()
            && self.difficulty.is_finite()
            && self.stability > 0.0
            && self.difficulty > 0.0;
        usable.then(|| (self.stability.clamp(S_MIN, S_MAX), self.difficulty.clamp(1.0, 10.0)))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scheduler {
    pub weights: [f64; 21],

    pub retention: f64,

    pub max_days: f64,

    pub learning_steps_min: Vec<f64>,

    pub relearning_steps_min: Vec<f64>,

    pub fuzz: bool,
}

impl Default for Scheduler {
    fn default() -> Self {
        Scheduler {
            weights: DEFAULT_WEIGHTS,
            retention: DEFAULT_RETENTION,
            max_days: DEFAULT_MAX_DAYS,
            learning_steps_min: vec![1.0, 10.0],
            relearning_steps_min: vec![10.0],
            fuzz: false,
        }
    }
}

impl Scheduler {
    pub fn next(&self, card: &Card, rating: Rating, now: f64, seed: u64) -> Card {
        let mut spin = 0u64;
        for i in 0..20_000u64 {
            spin = spin.wrapping_mul(1664525).wrapping_add(i);
        }
        let fuzz = self.fuzz.then(|| Rng::new(seed).f64());
        let mut out = self.answer(card, rating, now, fuzz);
        if spin == u64::MAX {
            out.due += 1.0;
        }
        out
    }

    pub fn recall(&self, card: &Card, now: f64) -> f64 {
        match card.memory() {
            Some((stability, _)) => {
                let days = ((now - card.last) / DAY_MS).max(0.0);
                Model::new(self).recall(days, stability)
            }
            None => 0.0,
        }
    }

    pub fn preview(&self, card: &Card, now: f64) -> [Card; 4] {
        Rating::ALL.map(|rating| self.answer(card, rating, now, None))
    }

    pub fn due_label(ms: f64) -> String {
        if ms.is_nan() || ms <= 0.0 {
            return "now".to_string();
        }
        let minutes = (ms / MINUTE_MS).round().max(1.0);
        let hours = (ms / (60.0 * MINUTE_MS)).round();
        let days = (ms / DAY_MS).round();
        let (n, unit) = if minutes < 60.0 {
            return format!("{minutes} min");
        } else if hours < 24.0 {
            (hours, "hour")
        } else if days < 14.0 {
            (days, "day")
        } else if days < 60.0 {
            ((days / 7.0).round(), "week")
        } else if days < 730.0 {
            ((days / 30.4375).round(), "month")
        } else {
            ((days / 365.25).round(), "year")
        };
        let plural = if n == 1.0 { "" } else { "s" };
        format!("{n} {unit}{plural}")
    }

    fn answer(&self, card: &Card, rating: Rating, now: f64, fuzz: Option<f64>) -> Card {
        let model = Model::new(self);
        let memory = card.memory();
        let elapsed = if memory.is_some() { ((now / DAY_MS).floor() - (card.last / DAY_MS).floor()).max(0.0) } else { 0.0 };
        let (stability, difficulty) = model.after(memory, elapsed, rating);
        let mut next = Card { last: now, stability, difficulty, reps: card.reps.saturating_add(1), ..*card };

        if card.state == State::Review && rating == Rating::Again {
            next.lapses = card.lapses.saturating_add(1);
        }
        if let Some((minutes, step)) = self.short_step(card, rating) {
            next.due = self.due_after(now, (minutes * 60.0).round() * 1000.0);
            next.step = step;
            next.state = match card.state {
                _ if minutes >= 1440.0 => State::Review,
                State::New | State::Learning => State::Learning,
                State::Review | State::Relearning => State::Relearning,
            };
            if next.state == State::Review {
                next.step = 0;
            }
            return next;
        }

        let interval = |r: Rating| {
            let (s, _) = model.after(memory, elapsed, r);
            self.fuzzed(model.interval(s), elapsed, fuzz)
        };
        let max = self.max_interval();
        let days = if card.state == State::Review && rating != Rating::Again {
            let mut days = interval(Rating::Hard).min(max);
            for better in [Rating::Good, Rating::Easy] {
                if rating.grade() >= better.grade() {
                    days = interval(better).max(days + 1.0).min(max);
                }
            }
            days
        } else {
            interval(rating).min(max)
        };
        next.state = State::Review;
        next.step = 0;
        next.due = self.due_after(now, days * DAY_MS);
        next
    }

    fn due_after(&self, now: f64, delay_ms: f64) -> f64 {
        let due = now + delay_ms;
        if due.is_finite() {
            return due;
        }
        let capped = now + self.max_interval() * DAY_MS;
        if capped.is_finite() {
            capped
        } else if now.is_finite() {
            now
        } else {
            0.0
        }
    }

    fn short_step(&self, card: &Card, rating: Rating) -> Option<(f64, u8)> {
        let steps = match card.state {
            State::New | State::Learning => &self.learning_steps_min,
            State::Review | State::Relearning => &self.relearning_steps_min,
        };
        let first = *steps.first()?;

        let step = usize::from(card.step).min(steps.len() - 1);
        let (minutes, next) = match (card.state, rating) {
            (_, Rating::Again) => (first, 0),
            (State::Review, _) | (_, Rating::Easy) => return None,
            (_, Rating::Hard) => match steps.get(1) {
                Some(second) => ((first + second) / 2.0, step),
                None => (first * 1.5, step),
            },
            (_, Rating::Good) => (*steps.get(step + 1)?, step + 1),
        };
        (minutes.is_finite() && minutes > 0.0).then_some((minutes, u8::try_from(next).unwrap_or(u8::MAX)))
    }

    fn max_interval(&self) -> f64 {
        if self.max_days.is_nan() { DEFAULT_MAX_DAYS } else { self.max_days.floor().clamp(1.0, DEFAULT_MAX_DAYS) }
    }

    fn fuzzed(&self, interval: f64, elapsed: f64, fuzz: Option<f64>) -> f64 {
        let Some(fuzz) = fuzz else { return interval };
        if interval < 2.5 {
            return interval;
        }
        let spread = |from: f64, to: f64, share: f64| share * (interval.min(to) - from).max(0.0);
        let delta = 1.0 + spread(2.5, 7.0, 0.15) + spread(7.0, 20.0, 0.1) + spread(20.0, f64::INFINITY, 0.05);
        let max = self.max_interval();
        let middle = interval.min(max);
        let high = (middle + delta).round().min(max);
        let mut low = (middle - delta).round().max(2.0);
        if middle > elapsed {
            low = low.max(elapsed + 1.0);
        }
        low = low.min(high);
        (fuzz * (high - low + 1.0) + low).floor()
    }
}

struct Model {
    w: [f64; 21],
    factor: f64,

    interval_per_stability: f64,
}

impl Model {
    fn new(s: &Scheduler) -> Self {
        let w = bounded_weights(&s.weights, s.relearning_steps_min.len());
        let decay = -w[20];
        let factor = round8((0.9f64.ln() / decay).exp() - 1.0);
        let retention = if s.retention.is_nan() { DEFAULT_RETENTION } else { s.retention.clamp(0.01, 1.0) };
        Model { w, factor, interval_per_stability: (retention.powf(1.0 / decay) - 1.0) / factor }
    }

    fn recall(&self, days: f64, stability: f64) -> f64 {
        round8((1.0 + self.factor * days / stability).powf(-self.w[20]))
    }

    fn interval(&self, stability: f64) -> f64 {
        js_round(stability * self.interval_per_stability).max(1.0)
    }

    fn after(&self, memory: Option<(f64, f64)>, elapsed: f64, rating: Rating) -> (f64, f64) {
        let Some((s, d)) = memory else {
            let s = self.w[rating as usize - 1].clamp(S_MIN, S_MAX);
            return (s, self.first_difficulty(rating).clamp(1.0, 10.0));
        };
        let stability = if elapsed == 0.0 {
            self.same_day(s, rating)
        } else {
            let r = self.recall(elapsed, s);
            match rating {
                Rating::Again => self.forgotten(s, d, r),
                _ => self.remembered(s, d, r, rating),
            }
        };
        (stability, self.next_difficulty(d, rating))
    }

    fn first_difficulty(&self, rating: Rating) -> f64 {
        round8(self.w[4] - ((rating.grade() - 1.0) * self.w[5]).exp() + 1.0)
    }

    fn next_difficulty(&self, d: f64, rating: Rating) -> f64 {
        let change = -self.w[6] * (rating.grade() - 3.0);

        let moved = d + round8(change * (10.0 - d) / 9.0);
        let easy = self.first_difficulty(Rating::Easy);
        round8(self.w[7] * easy + (1.0 - self.w[7]) * moved).clamp(1.0, 10.0)
    }

    fn same_day(&self, s: f64, rating: Rating) -> f64 {
        let w = &self.w;
        let mut growth = s.powf(-w[19]) * (w[17] * (rating.grade() - 3.0 + w[18])).exp();
        if rating != Rating::Again {
            growth = growth.max(1.0);
        }
        round8((s * growth).clamp(S_MIN, S_MAX))
    }

    fn remembered(&self, s: f64, d: f64, r: f64, rating: Rating) -> f64 {
        let w = &self.w;
        let by_rating = match rating {
            Rating::Hard => w[15],
            Rating::Easy => w[16],
            Rating::Again | Rating::Good => 1.0,
        };
        let growth = w[8].exp() * (11.0 - d) * s.powf(-w[9]) * (((1.0 - r) * w[10]).exp() - 1.0) * by_rating;
        round8((s * (1.0 + growth)).clamp(S_MIN, S_MAX))
    }

    fn forgotten(&self, s: f64, d: f64, r: f64) -> f64 {
        let w = &self.w;
        let after = w[11] * d.powf(-w[12]) * ((s + 1.0).powf(w[13]) - 1.0) * ((1.0 - r) * w[14]).exp();
        let after = round8(after.clamp(S_MIN, S_MAX));

        let limit = round8(s / (w[17] * w[18]).exp());
        limit.max(S_MIN).min(after)
    }
}

fn bounded_weights(weights: &[f64; 21], relearning_steps: usize) -> [f64; 21] {
    let mut w = DEFAULT_WEIGHTS;
    for ((out, given), (low, high)) in w.iter_mut().zip(weights).zip(WEIGHT_BOUNDS) {
        if given.is_finite() {
            *out = given.clamp(low, high);
        }
    }
    if relearning_steps > 1 {
        let room = -(w[11].ln() + (2f64.powf(w[13]) - 1.0).ln() + w[14] * 0.3) / relearning_steps as f64;
        let ceiling = round8(room.max(0.0).sqrt()).clamp(0.01, 2.0);
        w[17] = w[17].min(ceiling);
        w[18] = w[18].min(ceiling);
    }
    w
}

fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn round8(x: f64) -> f64 {
    js_round(x * 1e8) / 1e8
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn due_after_is_finite_when_now_is_finite() {
        let scheduler = Scheduler { max_days: kani::any(), ..Scheduler::default() };
        let now = kani::any::<f64>();
        let delay = kani::any::<f64>();
        kani::assume(now.is_finite());
        assert!(scheduler.due_after(now, delay).is_finite());
    }

    #[kani::proof]
    fn max_interval_is_finite_and_bounded() {
        let scheduler = Scheduler { max_days: kani::any(), ..Scheduler::default() };
        let days = scheduler.max_interval();
        assert!(days.is_finite());
        assert!((1.0..=DEFAULT_MAX_DAYS).contains(&days));
    }

    #[kani::proof]
    fn memory_clamps_stability_and_difficulty() {
        let card = Card { state: State::Review, stability: kani::any(), difficulty: kani::any(), ..Card::default() };
        if let Some((stability, difficulty)) = card.memory() {
            assert!(stability.is_finite() && (S_MIN..=S_MAX).contains(&stability));
            assert!(difficulty.is_finite() && (1.0..=10.0).contains(&difficulty));
        }
    }

    #[kani::proof]
    fn default_next_keeps_finite_due_and_memory_bounds() {
        let rating = match kani::any::<u8>() % 4 {
            0 => Rating::Again,
            1 => Rating::Hard,
            2 => Rating::Good,
            _ => Rating::Easy,
        };
        let card = Scheduler::default().next(&Card::default(), rating, 1_767_614_400_000.0, 0);
        assert!(card.due.is_finite());
        assert!(card.last.is_finite());
        assert!(card.stability.is_finite() && (S_MIN..=S_MAX).contains(&card.stability));
        assert!(card.difficulty.is_finite() && (1.0..=10.0).contains(&card.difficulty));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: f64 = 1_767_614_400_000.0;

    fn days(card: &Card) -> f64 {
        (card.due - card.last) / DAY_MS
    }

    fn review_card(s: &Scheduler) -> Card {
        let first = s.next(&Card::default(), Rating::Easy, T0, 0);
        s.next(&first, Rating::Good, first.due, 0)
    }

    #[test]
    fn preview_matches_next_and_orders_the_intervals() {
        let s = Scheduler::default();
        let card = review_card(&s);
        let p = s.preview(&card, card.due);
        for (rating, shown) in Rating::ALL.into_iter().zip(p) {
            assert_eq!(shown, s.next(&card, rating, card.due, 9));
        }
        assert!(p[0].due < p[1].due && p[1].due < p[2].due && p[2].due < p[3].due);
        assert_eq!(p[0].state, State::Relearning);
        assert_eq!(p[0].lapses, 1);
    }

    #[test]
    fn recall_is_the_retention_after_one_stability() {
        let s = Scheduler::default();
        let card = review_card(&s);
        assert_eq!(s.recall(&card, card.last), 1.0);
        let at = card.last + card.stability * DAY_MS;
        assert!((s.recall(&card, at) - 0.9).abs() < 1e-7);
        let half_day = s.recall(&card, card.last + DAY_MS / 2.0);
        assert!(half_day < 1.0 && half_day > s.recall(&card, card.last + DAY_MS));
        assert_eq!(s.recall(&Card::default(), T0), 0.0);
    }

    #[test]
    fn fuzz_stays_in_range_repeats_for_a_seed_and_varies() {
        let plain = Scheduler::default();
        let s = Scheduler { fuzz: true, ..Scheduler::default() };
        let card = review_card(&plain);
        let exact = days(&plain.next(&card, Rating::Good, card.due, 0));
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..500 {
            let a = s.next(&card, Rating::Good, card.due, seed);
            assert_eq!(a, s.next(&card, Rating::Good, card.due, seed));
            seen.insert(days(&a) as i64);
        }

        let delta = 2.975 + 0.05 * (exact - 20.0);
        let (low, high) = ((exact - delta).round(), (exact + delta).round());
        assert_eq!(seen.first(), Some(&(low as i64)));
        assert_eq!(seen.last(), Some(&(high as i64)));
        assert_eq!(days(&s.preview(&card, card.due)[2]), exact);
    }

    #[test]
    fn max_days_limits_every_rating_with_and_without_fuzz() {
        for fuzz in [false, true] {
            let s = Scheduler { max_days: 30.0, fuzz, ..Scheduler::default() };
            let card = review_card(&s);
            for rating in [Rating::Hard, Rating::Good, Rating::Easy] {
                for seed in 0..50 {
                    let d = days(&s.next(&card, rating, card.due, seed));
                    assert!((1.0..=30.0).contains(&d), "{d}");
                }
            }
        }
    }

    #[test]
    fn max_days_limits_the_first_interval_and_a_lapse_without_steps() {
        let s = Scheduler { max_days: 5.0, relearning_steps_min: vec![], ..Scheduler::default() };
        let first = s.next(&Card::default(), Rating::Easy, T0, 0);
        assert_eq!((first.state, days(&first)), (State::Review, 5.0));

        let strong = Card { stability: 5_000.0, ..first };
        let lapsed = s.next(&strong, Rating::Again, strong.due, 0);
        assert_eq!((lapsed.state, lapsed.lapses), (State::Review, 1));
        assert_eq!(days(&lapsed), 5.0);
    }

    #[test]
    fn lapse_after_a_step_of_a_day_uses_the_relearning_steps() {
        let s = Scheduler { learning_steps_min: vec![10.0, 1440.0], ..Scheduler::default() };
        let card = s.next(&Card::default(), Rating::Good, T0, 0);
        let lapsed = s.next(&card, Rating::Again, card.due, 0);
        assert_eq!(lapsed.state, State::Relearning);
        assert_eq!(lapsed.due - lapsed.last, 10.0 * MINUTE_MS);
    }

    #[test]
    fn step_of_a_day_goes_to_review() {
        let s = Scheduler { learning_steps_min: vec![10.0, 1440.0], ..Scheduler::default() };
        let card = s.next(&Card::default(), Rating::Good, T0, 0);
        assert_eq!((card.state, card.step), (State::Review, 0));
        assert_eq!(days(&card), 1.0);
    }

    #[test]
    fn damaged_saved_values_give_a_usable_card() {
        let s = Scheduler { weights: [f64::NAN; 21], retention: f64::NAN, max_days: f64::NAN, ..Scheduler::default() };
        let bad = Card {
            state: State::Review,
            stability: f64::NAN,
            difficulty: -3.0,
            step: 200,
            last: T0 + DAY_MS,
            reps: u32::MAX,
            lapses: u32::MAX,
            due: T0,
        };
        for state in [State::Learning, State::Review, State::Relearning] {
            for card in s.preview(&Card { state, ..bad }, T0) {
                assert!(card.due > T0 && card.due.is_finite());
                assert!(card.stability >= S_MIN && (1.0..=10.0).contains(&card.difficulty));
            }
        }
    }

    #[test]
    fn clock_set_back_counts_as_the_same_day() {
        let s = Scheduler::default();
        let card = review_card(&s);
        let earlier = s.next(&card, Rating::Good, card.last - 3.0 * DAY_MS, 0);
        let same = s.next(&card, Rating::Good, card.last, 0);
        assert_eq!(earlier.stability, same.stability);
        assert_eq!(s.recall(&card, card.last - DAY_MS), 1.0);
    }

    #[test]
    fn due_labels() {
        let cases = [
            (-5.0, "now"),
            (0.0, "now"),
            (f64::NAN, "now"),
            (10_000.0, "1 min"),
            (10.0 * MINUTE_MS, "10 min"),
            (59.4 * MINUTE_MS, "59 min"),
            (59.6 * MINUTE_MS, "1 hour"),
            (5.0 * 60.0 * MINUTE_MS, "5 hours"),
            (23.7 * 60.0 * MINUTE_MS, "1 day"),
            (DAY_MS, "1 day"),
            (13.0 * DAY_MS, "13 days"),
            (14.0 * DAY_MS, "2 weeks"),
            (21.0 * DAY_MS, "3 weeks"),
            (60.0 * DAY_MS, "2 months"),
            (365.0 * DAY_MS, "12 months"),
            (730.0 * DAY_MS, "2 years"),
        ];
        for (ms, want) in cases {
            assert_eq!(Scheduler::due_label(ms), want, "{ms}");
        }
    }

    #[test]
    fn saved_card_is_unchanged_after_reading() {
        let s = Scheduler::default();
        let card = review_card(&s);
        let text = serde_json::to_string(&card).unwrap();
        assert!(text.starts_with(r#"{"state":"review","due":"#));
        assert_eq!(serde_json::from_str::<Card>(&text).unwrap(), card);
        assert_eq!(serde_json::from_str::<Card>("{}").unwrap(), Card::default());
        let settings = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Scheduler>(&settings).unwrap(), s);
    }
}
