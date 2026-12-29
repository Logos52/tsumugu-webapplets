use a110_layout_sorter::*;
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
fn the_parts_of_every_character_can_be_told_apart() {
    let h = Host::new();
    for c in &h.app().chars {
        let g = ts_kit::pad::from_files(&c.c).unwrap_or_else(|| panic!("no strokes of {}", c.c));
        let parts = written::of(c, &written::remade(c, g)).unwrap_or_else(|| panic!("the parts of {} are not known", c.c));
        assert!(parts.len() >= 2 && parts.iter().all(|p| !p.is_empty()), "{}: {parts:?}", c.c);
    }
    for s in &SHAPES {
        assert!(h.app().chars.iter().filter(|c| s.of.contains(&c.layout)).count() >= 8, "{}", s.name);
    }
}

#[test]
fn a_right_card_goes_on_by_itself_and_a_wrong_one_says_how_the_components_stand() {
    let mut h = Host::new();
    h.click("Start");
    let first = h.app().now.run.id().to_string();
    answer(&mut h, true);
    assert_eq!((h.state(), h.app().now.run.at()), ("sorting", 1));
    assert_eq!(h.app().now.last(), Some(first.as_str()));
    answer(&mut h, false);
    assert_eq!((h.state(), h.last().correct, h.last().error_type), ("told", Some(false), Some(ErrorType::Form)));
    assert!(h.shows("component"), "{}", h.text());
    h.key("Enter");
    assert_eq!((h.state(), h.app().now.run.at()), ("sorting", 2));
}

#[test]
fn a_character_that_went_badly_comes_back() {
    let mut h = Host::new();
    h.click("Start");
    let first = h.app().now.run.id().to_string();
    let g = h.app().now.groups[h.app().now.group()].clone();
    answer(&mut h, false);
    h.key("Enter");
    while h.state() != "done" {
        answer(&mut h, true);
        if h.state() == "told" {
            h.key("Enter");
        }
    }
    h.click("Practice again");
    let now = &h.app().now;
    assert!(!now.groups.contains(&g) || now.run.ids.contains(&first));
}
