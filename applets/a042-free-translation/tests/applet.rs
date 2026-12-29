use a042_free_translation::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::text;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn write(h: &mut Host, what: &str) {
    h.type_into("Your sentence", what);
    h.click_id("check");
}
fn model(h: &Host) -> String {
    text(&h.app().now().1.s.t)
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let right = model(h);
        match n % 3 {
            0 => write(h, &right),
            1 => {
                write(h, "我不知道");
                h.click_id("not");
            }
            _ => {
                write(h, "我不知道");
                h.click_id("same");
            }
        }
        h.wait(300.0);
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        let right = model(h);
        write(h, &right);
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_model_in_any_of_its_orders_is_right_at_once() {
    let mut n = 0;
    let all = Host::new().app().all.len();
    assert!(all > 150, "{all}");
    for seed in 0..6 {
        let mut h = Host::with(json!({ "seed": seed }));
        h.click("Start");
        while h.state() != "done" {
            let t = h.app().now().1.clone();
            let last = t.orders.last().unwrap().clone();
            n += usize::from(t.orders.len() > 1);
            if seed % 2 == 0 {
                write(&mut h, &text(&last));
            } else {
                let syl: Vec<String> =
                    last.iter().filter(|t| !t.is_punct()).flat_map(|t| zh::syl(&h.env(), &t.w)).map(|s| s.pinyin()).collect();
                write(&mut h, &syl.join(" "));
            }
            assert_eq!((h.state(), h.last().correct), ("checked", Some(true)), "{}", text(&last));
            h.click_id("next");
        }
    }
    assert!(n > 5, "{n}");
}

#[test]
fn other_words_are_held_beside_the_model_and_the_student_decides() {
    let mut h = Host::new();
    h.click("Start");
    let right = model(&h);
    assert!(!h.all_text().contains(&right));
    write(&mut h, "我不知道");
    assert_eq!(h.state(), "answering");
    assert!(h.results().is_empty() && h.app().now().0.beside);
    assert_eq!(h.focused(), Some("same"));
    h.click_id("same");
    assert_eq!((h.state(), h.last().correct), ("checked", Some(true)));
}
