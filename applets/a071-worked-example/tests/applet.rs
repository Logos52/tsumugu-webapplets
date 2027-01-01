use a071_worked_example::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn pick(h: &mut Host, right: bool) {
    let item = h.app().now().0;
    let i = item.order[item.picked.len()].iter().position(|i| (*i == 0) == right).unwrap();
    h.click_id(&format!("opt-{i}"));
}
fn answer(h: &mut Host, slip: Option<usize>) {
    for k in 0..h.app().now().0.order.len() {
        pick(h, slip != Some(k));
    }
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        answer(
            h,
            match n {
                1 => Some(1),
                3 => Some(0),
                _ => None,
            },
        );
        h.key("Enter");
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, None);
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_help_fades() {
    let mut h = Host::new();
    assert_eq!(h.app().all.len(), 20);
    h.click("Start");
    let mut steps = vec![];
    while h.state() != "done" {
        let (item, t) = h.app().now();
        steps.push(item.order.len());
        assert_eq!(h.has_id("example"), t.nth < 4, "{}", t.id);
        answer(&mut h, None);
        assert_eq!(h.last().correct, Some(true));
        assert!(h.has_id("table") && h.shows(&h.app().now().1.meaning()), "{}", h.text());
        h.click_id("next");
    }
    assert_eq!(steps, [1, 2, 3, 4, 4]);
}

#[test]
fn a_wrong_step_is_put_right_and_the_sentence_goes_on() {
    let mut h = Host::new();
    h.click("Start");
    answer(&mut h, None);
    h.click_id("next");
    pick(&mut h, false);
    assert!(h.state() == "answering" && h.shows(", not "), "{}", h.text());
    pick(&mut h, true);
    assert_eq!((h.state(), h.last().correct), ("checked", Some(false)));
}

#[test]
fn the_whole_sentence_stands_in_the_bar() {
    let mut h = Host::new();
    let env = h.env();
    let said = |id: &str| zh::sentence(&env, &h.app().all.iter().find(|t| t.id == id).unwrap().line());
    assert_eq!(said("fd-ba/1"), "Māma bǎ yīfú xǐ gānjìng le.");
    assert_eq!(said("fd-order/3"), "Wǒmen xīngqítiān zài cāntīng gēn nǎinai yīqǐ chīfàn.");
    h.click("Start");
    let whole = ts_kit::packs::text(&h.app().now().1.line());
    assert!(!h.shows(&whole));
    answer(&mut h, None);
    assert!(h.shows(&whole), "{}", h.text());
}
