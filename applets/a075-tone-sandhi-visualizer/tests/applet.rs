use a075_tone_sandhi_visualizer::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::lang::sandhi::Rule;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let (item, t) = h.app().now();
    let i = item.of.iter().position(|o| (*o == t.spoken) == right).unwrap();
    h.click_id(&format!("opt-{i}"));
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            let (item, t) = h.app().now();
            let key = item.of.iter().position(|o| *o == t.spoken).unwrap() + 1;
            h.key(&key.to_string());
        } else {
            answer(h, n % 4 != 2);
        }
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, true);
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_words_agree_with_the_list_that_was_checked_by_ear() {
    let h = Host::new();
    let env = h.env();
    let pairs = env.pack::<ts_kit::packs::SoundPack>("sounds").unwrap().pairs;
    let mut n = 0;
    for t in &h.app().all {
        if let Some(p) = pairs.iter().find(|p| p.w == t.word.w) {
            assert_eq!((&t.written, &t.spoken), (&p.citation, &p.spoken), "{}", p.w);
            n += 1;
        }
    }
    assert!(n >= 35, "{n}");
    let of = |rule: Option<Rule>| h.app().all.iter().filter(|t| t.rule == rule).map(|t| t.word.w.as_str()).collect::<Vec<_>>();
    println!("{:?}\n{:?}\n{:?}\n{:?}", of(Some(Rule::ThirdThird)), of(Some(Rule::Yi)), of(Some(Rule::Bu)), of(None));
    assert!(of(Some(Rule::ThirdThird)).len() >= 6 && of(Some(Rule::Yi)).len() >= 5 && of(Some(Rule::Bu)).len() >= 5);
}

#[test]
fn the_choices_hold_the_right_tones_once_and_the_written_ones() {
    for t in &Host::new().app().all {
        let of = t.fresh(&mut Rng::new(1)).of;
        assert_eq!(of.iter().filter(|o| **o == t.spoken).count(), 1, "{}", t.word.w);
        assert!(of.contains(&t.written) && of.len() == 3, "{}: {of:?}", t.word.w);
    }
}

#[test]
fn the_rule_waits_for_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..h.app().run.ids.len() {
        let (item, t) = h.app().now();
        let why = t.why(item, true);
        assert!(!h.all_text().contains(&why));
        answer(&mut h, true);
        assert!(h.all_text().contains(&why), "{why}");
        h.click_id("next");
    }
}
