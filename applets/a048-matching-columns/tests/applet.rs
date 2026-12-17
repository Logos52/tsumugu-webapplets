use a048_matching_columns::sheet::*;
use a048_matching_columns::*;
use ts_kit::host::{TestHost, all, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn size(h: &Host) -> usize {
    h.app().sheet().len()
}
/// Joins item `a` on the left with item `b` on the right.
fn join(h: &mut Host, a: usize, b: usize) {
    h.click_id(&format!("left-{a}"));
    h.click_id(&format!("right-{b}"));
}
fn join_all(h: &mut Host) {
    for i in 0..size(h) {
        join(h, i, i);
    }
}
/// Where an item lies in its column, counted from 1.
fn place(h: &Host, left: bool, i: usize) -> usize {
    let side = if left { &h.app().cols.left } else { &h.app().cols.right };
    side.iter().position(|x| *x == i).unwrap() + 1
}

/// The first sheet by pressing, with a mistake that is corrected and one that stays. The
/// second sheet by dragging. The third one with the keyboard alone.
fn play_mode(h: &mut Host, mode: &str) {
    h.click(mode);
    h.click("Start");
    join(h, 0, 1);
    join(h, 0, 0);
    join(h, 1, 2);
    join(h, 2, 1);
    if mode == "Answers" {
        h.click("Show the English");
    }
    for i in 3..size(h) {
        h.click_id(&format!("right-{i}"));
        h.click_id(&format!("left-{i}"));
    }
    h.click("Check");
    h.click("Next sheet");
    for i in 0..size(h) {
        if i % 2 == 0 {
            h.drag(&format!("left-{i}"), &format!("right-{i}"), 0);
        } else {
            h.drag(&format!("right-{i}"), &format!("left-{i}"), 0);
        }
        h.wait(FRAME);
    }
    h.key("Enter");
    h.wait(FRAME);
    h.key("Enter");
    h.wait(FRAME);
    while h.state() == "matching" {
        keys_only(h);
        h.key("Enter");
        h.wait(FRAME);
        h.key("Enter");
    }
}
/// A browser shows a change, and moves the focus, with the next frame.
const FRAME: f64 = 60.0;

fn keys_only(h: &mut Host) {
    for i in 0..size(h) {
        let (a, b) = (place(h, true, i), place(h, false, i));
        h.key(&a.to_string());
        h.wait(FRAME);
        h.key(&b.to_string());
        h.wait(FRAME);
    }
}
fn play(h: &mut Host) {
    play_mode(h, "Meanings");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn zhuyin_and_questions_are_played_to_the_end() {
    for (mode, file) in [("Zhuyin", "play-zhuyin"), ("Answers", "play-answers")] {
        let mut h = Host::new();
        play_mode(&mut h, mode);
        assert_eq!(h.state(), "done");
        assert_eq!(h.completes().len(), 1);
        h.keep(file);
    }
}

/// The lines on the screen: where they start and end, as places in the columns.
fn lines(h: &Host) -> Vec<(usize, usize)> {
    let n = size(h) as f32;
    let v = h.view();
    let mut out: Vec<(usize, usize)> = all(&v)
        .into_iter()
        .filter(|(_, e)| e.tag == "path" && e.get("d").is_some_and(|d| d.contains('C')) && !e.class.contains("fix") && e.key.is_some())
        .map(|(_, e)| {
            let d = e.get("d").unwrap();
            let y = |s: &str| (s.parse::<f32>().unwrap() / 100.0 * n + 0.5).round() as usize;
            let from = d.trim_start_matches("M0 ").split('C').next().unwrap();
            (y(from), y(d.rsplit(' ').next().unwrap()))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn matched_items_are_joined_by_drawn_lines() {
    for mode in ["Meanings", "Zhuyin", "Answers"] {
        let mut h = Host::new();
        h.click(mode);
        h.click("Start");
        assert!(lines(&h).is_empty());
        let mut want = Vec::new();
        for i in 0..size(&h) {
            join(&mut h, i, i);
            want.push((place(&h, true, i), place(&h, false, i)));
            want.sort();
            assert_eq!(lines(&h), want, "one line for each pair, from the one to the other");
        }
        // Joining an item again moves its line.
        let (a, b) = (0, 1);
        join(&mut h, a, b);
        assert!(lines(&h).contains(&(place(&h, true, a), place(&h, false, b))));
        assert_eq!(lines(&h).len(), size(&h) - 1);
    }
}

#[test]
fn pairing_works_by_keyboard() {
    for mode in ["Meanings", "Zhuyin", "Answers"] {
        let mut h = Host::new();
        h.click(mode);
        h.key("Enter");
        while h.state() == "matching" {
            keys_only(&mut h);
            assert!(h.app().cols.all_joined());
            h.key("Enter");
            assert_eq!(h.state(), "checked");
            h.key("Enter");
        }
        assert_eq!((h.state(), h.app().missed.len()), ("done", 0));
    }
    // Arrow keys and Enter do it too.
    let mut h = Host::new();
    h.key("Enter");
    assert_eq!(h.focused(), Some("left-0"));
    h.key("ArrowDown");
    h.key("Enter");
    for _ in 0..size(&h) {
        h.key("ArrowDown");
    }
    h.key("ArrowUp");
    let right = h.app().cols.right[size(&h) - 2];
    assert_eq!(h.focused(), Some(format!("right-{right}").as_str()));
    h.key("Enter");
    assert_eq!(h.app().cols.pairs, [(1, right)]);
    h.key("ArrowRight");
    assert!(h.focused().unwrap().starts_with("right-"));
}

/// Every sheet of many rounds: characters on the left, zhuyin on the right.
#[test]
fn columns_can_mix_traditional_characters_and_zhuyin() {
    for seed in 0..40 {
        let mut h = Host::with(json!({ "seed": seed, "options": { "mode": "zhuyin" } }));
        h.click("Start");
        assert_eq!(h.app().sheets.len(), SHEETS);
        while h.state() != "done" {
            let names = h.controls();
            for p in h.app().sheet() {
                assert!(p.w.chars().all(ts_kit::lang::script::is_han), "{}", p.w);
                assert!(names.contains(&p.w) && names.contains(&p.zy), "{} and {} are not in {names:?}", p.w, p.zy);
                assert!(!h.shows(&p.en), "the meaning comes after the check");
            }
            join_all(&mut h);
            h.click("Check");
            for p in h.app().sheet() {
                assert!(h.shows(&p.en));
            }
            h.key("Enter");
        }
    }
}

/// No item of a sheet has a second partner there.
#[test]
fn every_item_has_exactly_one_partner() {
    for seed in 0..60 {
        for mode in ["meanings", "zhuyin", "answers"] {
            let mut h = Host::with(json!({ "seed": seed, "options": { "mode": mode } }));
            h.click("Start");
            assert_eq!(h.app().sheets.len(), SHEETS, "{mode}");
            let mut seen = BTreeSet::new();
            for s in &h.app().sheets {
                assert_eq!(s.len(), h.app().mode.size(), "{mode}");
                for (i, a) in s.iter().enumerate() {
                    assert!(seen.insert(a.id.clone()), "{} comes twice in a round", a.id);
                    for b in &s[..i] {
                        if mode == "answers" {
                            let q = |p: &Pair| h.app().qa.iter().find(|q| q.id == p.id).unwrap().clone();
                            assert!(answers_apart(&q(a), &q(b)), "{} and {}", a.id, b.id);
                        } else {
                            assert!(a.zy != b.zy && !pick::same_meaning(&a.en, &b.en), "{} and {}", a.w, b.w);
                        }
                    }
                }
            }
        }
    }
}

/// Every question of the pack comes up in the end.
#[test]
fn all_questions_of_the_pack_are_used() {
    let mut h = Host::with(json!({ "options": { "mode": "answers" } }));
    let mut seen = BTreeSet::new();
    for _ in 0..4 {
        h.key("Enter");
        while h.state() != "done" {
            for p in h.app().sheet().to_vec() {
                let q = h.app().qa.iter().find(|q| q.id == p.id).unwrap().clone();
                let names = h.controls();
                assert!(names.contains(&ts_kit::packs::text(&q.q)) && names.contains(&ts_kit::packs::text(&q.show)));
                assert!(!h.shows(&q.q_en) && !h.shows(&q.show_en), "the English comes after the check");
                seen.insert(p.id);
            }
            join_all(&mut h);
            h.key("Enter");
            for p in h.app().sheet() {
                let q = h.app().qa.iter().find(|q| q.id == p.id).unwrap();
                assert!(h.shows(&q.q_en) && h.shows(&q.show_en));
            }
            h.key("Enter");
        }
    }
    assert_eq!(seen.len(), h.app().qa.len());
}

#[test]
fn the_check_gives_one_result_for_each_pair_and_shows_the_right_partners() {
    let mut h = Host::new();
    h.click("Start");
    let n = size(&h);
    join(&mut h, 0, 1);
    join(&mut h, 1, 0);
    for i in 2..n {
        join(&mut h, i, i);
    }
    assert!(h.results().is_empty());
    h.click("Check");
    assert_eq!(h.results().len(), n);
    assert_eq!(h.results().iter().filter(|r| r.correct == Some(false)).count(), 2);
    assert_eq!(h.results()[0].error_type, Some(ErrorType::Meaning));
    assert!(h.shows(&format!("{} of {n} pairs right", n - 2)));
    let v = h.view();
    assert_eq!(all(&v).iter().filter(|(_, e)| e.class.contains("fix")).count(), 2, "a right line for each wrong one");
}

#[test]
fn english_on_request_counts_as_a_hint() {
    let mut h = Host::with(json!({ "options": { "mode": "answers" } }));
    h.click("Start");
    h.key("e");
    let q = h.app().qa.iter().find(|q| q.id == h.app().sheet()[0].id).unwrap().q_en.clone();
    assert!(h.shows(&q));
    join_all(&mut h);
    h.click("Check");
    assert!(h.results().iter().all(|r| r.hints_used == Some(1)));
}

#[test]
fn a_short_list_is_filled_from_the_dictionary() {
    for mode in ["meanings", "zhuyin"] {
        let mut h = Host::with(json!({ "options": { "mode": mode }, "vocab": { "version": 1, "source": "student", "items": [
            { "id": "a", "hanzi": "買", "zhuyin": "ㄇㄞˇ", "gloss": "to buy" }
        ]}}));
        h.click("Start");
        assert_eq!(size(&h), 5);
        assert!(h.app().sheets.iter().flatten().any(|p| p.w == "買"));
    }
}

#[test]
fn a_reload_keeps_the_lines() {
    let mut h = Host::with(json!({ "options": { "mode": "answers" } }));
    h.click("Start");
    join(&mut h, 1, 2);
    h.click_id("left-0");
    let before = (h.app().cols.clone(), h.app().sheets.clone());
    h.reload();
    assert_eq!((h.app().cols.clone(), h.app().sheets.clone()), before);
    assert_eq!(h.state(), "matching");
}
