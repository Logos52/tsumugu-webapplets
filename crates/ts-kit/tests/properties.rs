use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use serde_json::json;
use ts_core::host::TestHost;
use ts_core::prelude::*;
use ts_kit::gaps::Gaps;
use ts_kit::order;
use ts_kit::packs::SentencePack;
use ts_kit::run::{Mark, Run, Stage};

struct Round {
    run: Run,
}

impl Applet for Round {
    type Msg = u8;
    const META: Meta = Meta {
        no: 0,
        slug: "round",
        title: "Round",
        how: "Answer.",
        packs: &[],
        states: &["idle", "ask", "told", "done", "error"],
        keys: &[],
        note: "",
    };

    fn init(_: &mut Cx<u8>, _: Option<Value>) -> Result<Self, Fault> {
        Ok(Round { run: Run::start(vec!["a".into(), "b".into()], 0.0) })
    }

    fn update(&mut self, msg: u8, cx: &mut Cx<u8>) {
        match msg {
            1 => {
                self.run.judge(cx, Mark::Right, "go");
            }
            _ => {
                self.run.next(cx, json!({}));
            }
        }
    }

    fn view(&self, _: &Vx) -> Node<u8> {
        div().text(self.run.id().to_string())
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "ask",
            Stage::Told => "told",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!({ "stage": self.state() })
    }
}

#[test]
fn a_second_next_after_the_round_does_not_complete_again() {
    let mut host = TestHost::<Round>::new();
    host.strict = false;
    host.msg(1);
    host.msg(0);
    host.msg(1);
    host.msg(0);
    assert_eq!(host.completes().len(), 1);
    host.msg(0);
    assert_eq!(host.completes().len(), 1);
    assert_eq!(host.app().run.stage, Stage::Done);
}

fn cfg() -> Config {
    Config { cases: 64, failure_persistence: None, rng_seed: RngSeed::Fixed(0x5453_5553_0007), ..Config::default() }
}

proptest! {
    #![proptest_config(cfg())]

    #[test]
    fn a_used_gap_word_stays_in_at_most_one_gap(gaps in 1usize..5, words in 2usize..6, picks in prop::collection::vec(0usize..6, 1..16)) {
        let mut board = Gaps::new(gaps, (0..words).collect());
        for pick in picks {
            let word = pick % words;
            if board.used(word) {
                let before = board.fill.clone();
                let placed = board.fill.iter().filter(|slot| **slot == Some(word)).count();
                prop_assert_eq!(placed, 1);
                prop_assert_eq!(board.fill.clone(), before);
            } else {
                let empty = board.fill.iter().position(Option::is_none);
                if let Some(i) = empty {
                    board.active = i;
                    board.fill[i] = Some(word);
                }
            }
            let mut seen = vec![0; words];
            for slot in board.fill.iter().flatten() {
                seen[*slot] += 1;
                prop_assert_eq!(seen[*slot], 1);
            }
        }
    }
}

#[test]
fn a_reason_for_a_wrong_order_holds_in_every_accepted_order() {
    let pack: SentencePack = serde_json::from_str(include_str!("../../../packs/sentences.json")).unwrap();
    let mut rng = ts_core::prelude::Rng::new(3);
    let (mut wrong, mut silent) = (0, vec![]);
    for s in &pack.sentences {
        let words = s.words();
        for _ in 0..40 {
            let mut laid: Vec<usize> = (0..words.len()).collect();
            rng.shuffle(&mut laid);
            let near = order::nearest(s, &laid);
            assert!(order::is_right(s, &near), "{}: {near:?}", s.id);
            let mut same = near.clone();
            same.sort_unstable();
            assert_eq!(same, (0..words.len()).collect::<Vec<_>>(), "{}", s.id);
            if order::is_right(s, &laid) {
                assert_eq!(order::why(s, &laid), None);
                assert!(near == laid, "{}: a right order stays as it is", s.id);
                continue;
            }
            wrong += 1;
            let Some(r) = order::why(s, &laid) else {
                silent.push(s.id.clone());
                continue;
            };
            let at = |o: &[usize], i: usize| o.iter().position(|x| *x == i).unwrap();
            assert!(at(&laid, r.first) > at(&laid, r.then), "{}: {}", s.id, r.text);
            let model: Vec<usize> = (0..words.len()).collect();
            assert!(std::iter::once(&model).chain(&s.orders).all(|o| at(o, r.first) < at(o, r.then)), "{}: {}", s.id, r.text);
        }
    }
    assert!(wrong > 6000 && silent.len() * 100 < wrong, "{} of {wrong} wrong orders have no reason: {silent:?}", silent.len());
}
