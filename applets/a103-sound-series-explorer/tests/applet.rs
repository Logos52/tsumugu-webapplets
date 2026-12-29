use a103_sound_series_explorer::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let (item, s) = h.app().now();
    let mut want: Vec<usize> = (0..item.of.len()).filter(|i| App::member(s, &item.of[*i]).unwrap().regular).collect();
    if !right {
        want = (0..item.of.len()).filter(|i| !want.contains(i)).collect();
    }
    for i in want {
        h.click_id(&format!("opt-{i}"));
    }
    h.click_id("check");
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 2 {
            h.key("1");
            h.key("1");
        }
        answer(h, n != 1 && n != 3);
        h.key("Enter");
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, true);
        h.click_id("next");
    }
}
fn only(sound: &str) -> Host {
    let series: Vec<_> = Host::new().app().series.iter().filter(|s| s.sound == sound).cloned().collect();
    let pack = json!({ "version": 1, "parts": [], "chars": [], "series": series, "families": [], "lookalikes": [], "words": [] });
    let mut h = Host::with(json!({ "packs": { "components": pack } }));
    h.click("Start");
    h
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_character_counts_as_read_alike_only_when_the_syllable_is_the_same() {
    use ts_kit::lang::syllable::parse_pinyin;
    let base = |py: &str| parse_pinyin(py).unwrap()[0].base.clone();
    for s in &Host::new().app().series {
        for m in &s.members {
            assert_eq!(m.regular, base(&m.py) == base(&s.py), "{} in {}", m.c, s.sound);
            let g = ts_kit::pad::from_files(&m.c).unwrap();
            assert!(g.make.components.iter().any(|p| p.name == s.sound), "{} has no {}", m.c, s.sound);
        }
    }
}

#[test]
fn the_reason_says_how_far_the_component_can_be_trusted() {
    let h = only("青");
    assert_eq!(h.app().why(false), ["4 of 7 are read qing.", "精 and 睛 only rhyme with 青.", "猜 sounds different today."]);
    assert_eq!(only("馬").app().why(false), ["All 5 are read ma, so you can trust 馬."]);
    assert_eq!(only("寺").app().why(false)[0], "None of the 6 is read si.");
}

#[test]
fn choosing_none_is_an_answer_too() {
    let mut h = only("寺");
    assert!(h.controls().iter().any(|c| c == "None of them"));
    h.click("None of them");
    assert_eq!((h.state(), h.last().correct), ("told", Some(true)));
    let mut h = only("青");
    h.click("None of them");
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Syllable)));
}

#[test]
fn nothing_shows_a_reading_before_the_check() {
    let h = only("青");
    for m in &h.app().series[0].members {
        assert!(!h.all_text().contains(&m.en), "{}", m.en);
    }
}
