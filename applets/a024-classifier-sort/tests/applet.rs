use a024_classifier_sort::*;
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
    for n in 0..h.app().now.run.ids.len() {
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
fn a_thing_fits_only_one_of_the_three() {
    let mut h = Host::new();
    h.click("Start");
    let mut met = vec![];
    for _ in 0..8 {
        let now = &h.app().now;
        assert!(now.groups.len() == 3 && now.run.ids.len() >= 9, "{:?}", now.groups);
        for (w, g) in now.run.ids.iter().zip(&now.right) {
            let fits: Vec<&String> = h.app().noun(w).unwrap().accept.iter().filter(|a| now.groups.contains(a)).collect();
            assert_eq!(fits, [&now.groups[*g]], "{w}");
        }
        met.extend(now.groups.clone());
        while h.state() == "sorting" {
            answer(&mut h, true);
        }
        h.key("Enter");
        h.click("Practice again");
    }
    met.sort();
    met.dedup();
    assert!(met.len() >= 9, "{met:?}");
}

#[test]
fn a_wrong_one_is_said_with_its_measure_word() {
    let mut h = Host::new();
    h.click("Start");
    let (w, c) = (h.app().now.run.id().to_string(), h.app().now.groups[h.app().now.group()].clone());
    answer(&mut h, false);
    assert!(h.state() == "told" && h.shows(&format!("一{c}{w}")), "{}", h.text());
}
