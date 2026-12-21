use crate::DAY_MS;
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

pub const TARGET: f64 = 0.8;

const AVOID: usize = 3;

const LIMIT: f64 = 6.0;

struct Pace {
    first: f64,

    settle: f64,

    least: f64,

    half_life: f64,
}

const GENERAL: Pace = Pace { first: 0.8, settle: 0.25, least: 0.02, half_life: 365.0 };
const SKILL: Pace = Pace { first: 0.3, settle: 0.2, least: 0.04, half_life: 30.0 };
const ITEM: Pace = Pace { first: 0.2, settle: 0.1, least: 0.05, half_life: 7.0 };

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Strength {
    start: f64,

    change: f64,

    at: f64,
    answers: u32,
}

impl Strength {
    fn at(&self, now: f64, pace: &Pace) -> f64 {
        let days = ((now - self.at) / DAY_MS).max(0.0);
        self.start + self.change * 0.5f64.powf(days / pace.half_life)
    }

    fn learn(&mut self, error: f64, now: f64, pace: &Pace) {
        let step = (pace.first / (1.0 + pace.settle * f64::from(self.answers))).max(pace.least);
        let value = (self.at(now, pace) + step * error).clamp(-LIMIT, LIMIT);
        self.change = value - self.start;
        self.at = now;
        self.answers = self.answers.saturating_add(1);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate<'a> {
    pub item: &'a str,
    pub skill: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model {
    general: Strength,
    skills: BTreeMap<String, Strength>,
    items: BTreeMap<String, Strength>,

    recent: VecDeque<String>,
}

impl Model {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_difficulty(&mut self, item: &str, difficulty: f64) {
        if difficulty.is_finite() {
            self.items.entry(item.to_string()).or_default().start = -difficulty.clamp(-LIMIT, LIMIT);
        }
    }

    pub fn predict(&self, item: &str, skill: &str, now: f64) -> f64 {
        let skill = self.skills.get(skill).map_or(0.0, |s| s.at(now, &SKILL));
        let item = self.items.get(item).map_or(0.0, |s| s.at(now, &ITEM));
        logistic(self.general.at(now, &GENERAL) + skill + item)
    }

    pub fn answer(&mut self, item: &str, skill: &str, correct: bool, now: f64) {
        let error = f64::from(u8::from(correct)) - self.predict(item, skill, now);
        self.general.learn(error, now, &GENERAL);
        let skill = self.skills.entry(skill.to_string()).or_default();
        skill.learn(error, now, &SKILL);
        let strength = self.items.entry(item.to_string()).or_default();
        strength.learn(error, now, &ITEM);

        self.recent.retain(|r| r != item);
        self.recent.push_front(item.to_string());
        self.recent.truncate(AVOID);
    }

    pub fn pick(&self, candidates: &[Candidate], now: f64, target: f64, seed: u64) -> Option<usize> {
        let target = if target.is_finite() { target } else { TARGET };

        let age = |c: &Candidate| {
            let place = self.recent.iter().take(AVOID).position(|r| r == c.item);
            place.unwrap_or(AVOID)
        };
        let oldest = candidates.iter().map(age).max()?;
        let distance = |c: &Candidate| (self.predict(c.item, c.skill, now) - target).abs();
        let scored: Vec<(usize, f64)> =
            candidates.iter().enumerate().filter(|(_, c)| age(c) == oldest).map(|(i, c)| (i, distance(c))).collect();
        let best = scored.iter().map(|s| s.1).fold(f64::INFINITY, f64::min);
        let equal: Vec<usize> = scored.iter().filter(|s| s.1 <= best + 1e-9).map(|s| s.0).collect();
        Rng::new(seed).pick(&equal).copied()
    }
}

fn logistic(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: f64 = 1_767_614_400_000.0;
    const TONES: [&str; 4] = ["tone 1", "tone 2", "tone 3", "tone 4"];
    const ABILITIES: [f64; 3] = [-1.5, 0.0, 1.5];
    const POOL: usize = 60;
    const ANSWERS: usize = 400;
    const WARM_UP: usize = 15;

    struct Learner {
        ability: f64,

        skills: [f64; 4],

        difficulty: Vec<f64>,

        practice: Vec<(f64, f64)>,

        gain: f64,
    }

    impl Learner {
        fn practised(&self, item: usize, now: f64) -> f64 {
            let (gain, at) = self.practice[item];
            gain * 0.5f64.powf((now - at) / DAY_MS / 7.0)
        }

        fn chance(&self, item: usize, now: f64) -> f64 {
            logistic(self.ability + self.skills[item % 4] + self.practised(item, now) - self.difficulty[item])
        }

        fn practise(&mut self, item: usize, now: f64) {
            self.practice[item] = (self.practised(item, now) + self.gain, now);
        }
    }

    struct Step {
        predicted: f64,
        truth: f64,
        difficulty: f64,
    }

    fn simulate(ability: f64, gain: f64, seed: u64) -> Vec<Step> {
        let mut rng = Rng::new(seed);
        let names: Vec<String> = (0..POOL).map(|i| format!("word {i}")).collect();
        let mut model = Model::new();
        let mut learner =
            Learner { ability, skills: [0; 4].map(|_| rng.f64() - 0.5), difficulty: Vec::new(), practice: vec![(0.0, T0); POOL], gain };
        for (i, name) in names.iter().enumerate() {
            let label = -4.0 + 8.0 * ((i * 7 % POOL) as f64 + 0.5) / POOL as f64;
            model.set_difficulty(name, label);
            learner.difficulty.push(label + rng.f64() + rng.f64() - 1.0);
        }
        let pool: Vec<Candidate> = names.iter().enumerate().map(|(i, item)| Candidate { item, skill: TONES[i % 4] }).collect();
        let mut last = Vec::new();
        (0..ANSWERS)
            .map(|n| {
                let now = T0 + (n / 20) as f64 * DAY_MS + (n % 20) as f64 * 30_000.0;
                let i = model.pick(&pool, now, TARGET, rng.next_u64()).unwrap();
                assert!(!last.iter().rev().take(AVOID).any(|&j| j == i));
                last.push(i);
                let step = Step {
                    predicted: model.predict(pool[i].item, pool[i].skill, now),
                    truth: learner.chance(i, now),
                    difficulty: learner.difficulty[i],
                };
                let correct = rng.f64() < step.truth;
                model.answer(pool[i].item, pool[i].skill, correct, now);
                learner.practise(i, now);
                step
            })
            .collect()
    }

    fn mean(values: impl Iterator<Item = f64>) -> f64 {
        let (sum, n) = values.fold((0.0, 0), |(s, n), v| (s + v, n + 1));
        sum / f64::from(n)
    }

    #[test]
    fn predicted_chance_stays_between_070_and_090_after_the_warm_up() {
        for gain in [0.0, 0.15, 0.3] {
            for ability in ABILITIES {
                for seed in 0..20 {
                    let steps = simulate(ability, gain, seed);
                    for (n, step) in steps.iter().enumerate().skip(WARM_UP) {
                        assert!(
                            (0.70..=0.90).contains(&step.predicted),
                            "gain {gain}, ability {ability}, seed {seed}, answer {n}: {}",
                            step.predicted
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn predictions_agree_with_the_hidden_chance() {
        let mut difficulty = Vec::new();
        for ability in ABILITIES {
            let steps: Vec<Step> = (0..20).flat_map(|seed| simulate(ability, 0.0, seed).into_iter().skip(WARM_UP)).collect();
            let bias = mean(steps.iter().map(|s| s.truth - s.predicted));
            let square = mean(steps.iter().map(|s| (s.truth - s.predicted).powi(2)));
            assert!(bias.abs() < 0.05, "ability {ability}: bias {bias}");
            assert!(square.sqrt() < 0.08, "ability {ability}: {}", square.sqrt());
            difficulty.push(mean(steps.iter().map(|s| s.difficulty)));
        }

        assert!(difficulty[1] - difficulty[0] > 1.2, "{difficulty:?}");
        assert!(difficulty[2] - difficulty[1] > 1.2, "{difficulty:?}");
    }

    #[test]
    fn learner_who_improves_with_practice_is_not_overrated() {
        for ability in ABILITIES {
            let steps: Vec<Step> = (0..20).flat_map(|seed| simulate(ability, 0.15, seed).into_iter().skip(WARM_UP)).collect();

            let bias = mean(steps.iter().map(|s| s.truth - s.predicted));
            assert!((0.0..0.12).contains(&bias), "ability {ability}: {bias}");
        }
    }

    #[test]
    fn answers_move_the_item_and_the_skill() {
        let mut m = Model::new();
        assert_eq!(m.predict("買", "tone 3", T0), 0.5);
        for n in 0..8 {
            let now = T0 + f64::from(n) * 30_000.0;
            m.answer("買", "tone 3", false, now);
            m.answer("賣", "tone 4", true, now);
        }
        let now = T0 + 300_000.0;
        assert!(m.predict("買", "tone 3", now) < 0.35);
        assert!(m.predict("賣", "tone 4", now) > 0.65);

        assert!(m.predict("馬", "tone 3", now) < m.predict("罵", "tone 4", now) - 0.1);
    }

    #[test]
    fn what_was_learned_fades_with_time() {
        let mut m = Model::new();
        for _ in 0..5 {
            m.answer("謝謝", "word", true, T0);
        }
        let after = |days: f64| m.predict("謝謝", "word", T0 + days * DAY_MS);
        assert!(after(0.0) > after(7.0) && after(7.0) > after(60.0));
        assert!(after(60.0) > 0.5);
        assert_eq!(after(-1.0), after(0.0), "a clock set back changes nothing");
    }

    #[test]
    fn difficulty_sets_the_first_estimate_and_keeps_later_learning() {
        let mut m = Model::new();
        m.set_difficulty("我", -1.4);
        m.set_difficulty("鬱", 3.0);
        m.set_difficulty("他", f64::NAN);
        assert!((m.predict("我", "字", T0) - 0.8).abs() < 0.01);
        assert!(m.predict("鬱", "字", T0) < 0.06);
        assert_eq!(m.predict("他", "字", T0), 0.5);

        m.answer("鬱", "字", true, T0);
        let learned = m.predict("鬱", "字", T0);
        m.set_difficulty("鬱", 3.0);
        assert_eq!(m.predict("鬱", "字", T0), learned);
    }

    fn pool<'a>(items: &[&'a str]) -> Vec<Candidate<'a>> {
        items.iter().map(|item| Candidate { item, skill: "字" }).collect()
    }

    #[test]
    fn pick_takes_the_item_nearest_the_target() {
        let mut m = Model::new();
        m.set_difficulty("我", -4.0);
        m.set_difficulty("店", -1.4);
        m.set_difficulty("鬱", 3.0);
        let c = pool(&["我", "鬱", "店"]);
        assert_eq!(m.pick(&c, T0, 0.8, 1), Some(2));
        assert_eq!(m.pick(&c, T0, 0.05, 1), Some(1));
        assert_eq!(m.pick(&c, T0, 0.99, 1), Some(0));
        assert_eq!(m.pick(&c, T0, f64::NAN, 1), Some(2));
        assert_eq!(m.pick(&[], T0, 0.8, 1), None);
    }

    #[test]
    fn pick_returns_the_longest_unseen_when_all_are_recent() {
        let mut m = Model::new();
        for w in ["一", "二", "三"] {
            m.answer(w, "字", true, T0);
        }
        assert_eq!(m.pick(&pool(&["三", "二", "一"]), T0, 0.8, 1), Some(2));
        assert_eq!(m.pick(&pool(&["三", "二"]), T0, 0.8, 1), Some(1));
        assert_eq!(m.pick(&pool(&["三"]), T0, 0.8, 1), Some(0));
        assert_eq!(m.pick(&pool(&["三", "四"]), T0, 0.8, 1), Some(1));
    }

    #[test]
    fn seed_decides_between_equal_items_and_repeats() {
        let m = Model::new();
        let c = pool(&["一", "二", "三", "四"]);
        let picks: std::collections::BTreeSet<_> = (0..100).map(|seed| m.pick(&c, T0, 0.8, seed)).collect();
        assert_eq!(picks.len(), 4);
        assert_eq!(m.pick(&c, T0, 0.8, 5), m.pick(&c, T0, 0.8, 5));
    }

    #[test]
    fn saved_model_is_unchanged_after_reading() {
        let mut m = Model::new();
        m.set_difficulty("捷運", 0.5);
        m.answer("捷運", "tone 2", true, T0);
        let text = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<Model>(&text).unwrap(), m);
        assert_eq!(serde_json::from_str::<Model>("{}").unwrap(), Model::new());
    }
}
