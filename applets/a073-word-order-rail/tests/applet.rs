use a073_word_order_rail::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let mut lanes = h.app().now().1.right();
    if !right {
        lanes.swap(1, 4);
    }
    for (g, part) in lanes.iter().enumerate() {
        if let Some(i) = part {
            h.click_id(&format!("gap-{g}"));
            h.click_id(&format!("word-{i}"));
        }
    }
    h.key("Enter");
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        match n {
            1 => answer(h, false),
            2 => {
                for (g, part) in h.app().now().1.right().iter().enumerate() {
                    if let Some(i) = part {
                        h.drag(&i.to_string(), &format!("gap-{g}"), 0);
                    }
                }
                h.click("Check");
            }
            _ => answer(h, true),
        }
        h.click_id("next");
    }
    h.click_id("missed");
    answer(h, true);
    h.click_id("next");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_sentence_runs_through_its_lanes_in_order() {
    let h = Host::new();
    assert!(h.app().all.len() >= 25, "{}", h.app().all.len());
    for t in &h.app().all {
        let words: String = t.parts.iter().map(|p| ts_kit::packs::text(&p.1)).collect();
        assert_eq!(format!("{words}。"), ts_kit::packs::text(&t.t), "{}", t.id);
        assert!(t.parts.windows(2).all(|p| p[0].0 < p[1].0), "{}", t.id);
    }
}

#[test]
fn a_mistake_names_the_part_and_shows_the_order() {
    let mut h = Host::new();
    h.click("Start");
    answer(&mut h, false);
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Order)));
    assert!(h.shows("The right order") && h.shows("says when. It comes after"), "{}", h.text());
    let shown = h.text();
    h.reload();
    assert_eq!(h.text(), shown);
}
