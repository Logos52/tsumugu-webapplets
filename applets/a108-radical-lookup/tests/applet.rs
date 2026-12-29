use a108_radical_lookup::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let (_, t) = h.app().now();
    let i = if right { t.right } else { usize::from(t.right == 0) };
    h.click_id(&format!("opt-{i}"));
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            let key = h.app().now().1.right + 1;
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
fn every_radical_is_one_component_and_the_other_strokes_add_up() {
    let h = Host::new();
    let all = &h.app().all;
    assert!(all.len() >= 200, "{}", all.len());
    for t in all {
        let g = ts_kit::pad::from_files(&t.c.w).unwrap();
        assert_eq!(g.make, t.make, "{}", t.c.w);
        assert_eq!(g.count() - t.make.components[t.right].strokes.len(), usize::from(t.rest), "{}", t.c.w);
    }
    let of = |c: &str| all.iter().find(|t| t.c.w == c).map(|t| t.radical.c.clone());
    let want =
        [("媽", "女"), ("筷", "竹"), ("過", "辵"), ("飯", "食"), ("紅", "糸"), ("忙", "心"), ("花", "艸"), ("到", "刀"), ("跑", "足")];
    for (c, r) in want {
        assert_eq!(of(c).as_deref(), Some(r), "{c}");
    }
}

#[test]
fn the_reason_names_the_radical_and_counts_the_rest() {
    let h = Host::new();
    let why = |c: &str| {
        let t = h.app().all.iter().find(|t| t.c.w == c).unwrap();
        t.why(&Item::default(), true)
    };
    assert_eq!(why("媽"), "媽 is filed under 女, “woman”, with 10 more strokes.");
    assert!(why("過").starts_with("The radical here is a form of 辵. 過 is filed under 辵"), "{}", why("過"));
}

#[test]
fn the_name_of_the_radical_waits_for_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..h.app().run.ids.len() {
        assert!(!h.all_text().contains("is filed under"));
        answer(&mut h, true);
        assert!(h.all_text().contains("is filed under"));
        h.click_id("next");
    }
}
