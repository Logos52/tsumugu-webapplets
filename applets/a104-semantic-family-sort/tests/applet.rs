use a104_semantic_family_sort::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let s = &h.app().now;
    let g = if right { s.group() } else { (s.group() + 1) % s.groups.len() };
    h.click_id(&format!("group-{g}"));
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..12 {
        match n {
            1 | 5 => {
                answer(h, false);
                h.key("Enter");
            }
            2 => {
                let key = (h.app().now.group() + 1).to_string();
                h.key(&key);
            }
            3 => {
                let (id, g) = (h.app().now.run.id().to_string(), h.app().now.group());
                h.drag(&id, &format!("group-{g}"), 0);
            }
            _ => answer(h, true),
        }
    }
    assert_eq!(h.state(), "told");
    h.key("Enter");
    h.click_id("missed");
    answer(h, true);
    answer(h, true);
    h.key("Enter");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_character_holds_the_component_of_its_family() {
    let h = Host::new();
    let mut seen = 0;
    for f in &h.app().families {
        let s = sign(&f.part).unwrap();
        assert!(f.members.len() >= 6, "{}", f.part);
        for m in &f.members {
            let g = ts_kit::pad::from_files(&m.w).unwrap_or_else(|| panic!("no strokes of {}", m.w));
            let own = strokes_of(&g, s);
            assert!(own.len() >= 3 && own.len() < g.count(), "{} in {}: {own:?}", f.part, m.w);
            seen += 1;
        }
    }
    assert_eq!(seen, 72);
}

#[test]
fn a_right_card_goes_on_by_itself_and_a_wrong_one_shows_the_component() {
    let mut h = Host::new();
    h.click("Start");
    let first = h.app().now.run.id().to_string();
    assert!(!h.shows("Heart") || h.app().now.groups.iter().any(|g| g == "心"));
    answer(&mut h, true);
    assert_eq!((h.state(), h.app().now.run.at()), ("sorting", 1));
    assert_eq!(h.app().now.last(), Some(first.as_str()));
    answer(&mut h, false);
    assert_eq!((h.state(), h.last().correct, h.last().error_type), ("told", Some(false), Some(ErrorType::Meaning)));
    assert!(h.shows("Look at the blue component") && h.shows("stands for"), "{}", h.text());
    h.key("Enter");
    assert_eq!((h.state(), h.app().now.run.at()), ("sorting", 2));
}

#[test]
fn a_family_that_went_badly_comes_back() {
    let mut h = Host::new();
    h.click("Start");
    let groups = h.app().now.groups.clone();
    while h.state() != "done" {
        answer(&mut h, false);
        h.key("Enter");
    }
    h.click("Practice again");
    let mut again = h.app().now.groups.clone();
    let mut before = groups;
    again.sort();
    before.sort();
    assert_eq!(again, before);
}
