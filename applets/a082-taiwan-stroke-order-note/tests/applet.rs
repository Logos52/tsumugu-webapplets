use a082_taiwan_stroke_order_note::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::WritingPack;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn pick(h: &mut Host, right: bool) {
    let i = if right { h.app().right() } else { 1 - h.app().right() };
    h.click(&format!("Picture {}", i + 1));
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        pick(h, n != 1);
        h.settle(20_000.0);
        if n == 1 {
            h.click("Play again");
            h.settle(20_000.0);
            h.focus("next");
        }
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_orders_are_the_checked_ones() {
    let pack: WritingPack = Host::new().env().pack("writing").unwrap();
    assert_eq!(pack.region.len(), MAINLAND.len());
    for r in &pack.region {
        let order = mainland(&r.c).unwrap_or_else(|| panic!("{} has no order", r.c));
        let mut all: Vec<usize> = order.iter().flatten().copied().collect();
        if let Some((_, rest)) = r.checked.split_once("in the order ") {
            let listed: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
            let ours: Vec<String> = all.iter().map(|i| (i + 1).to_string()).collect();
            assert_eq!(ours.join("-"), listed, "{}", r.c);
        } else {
            assert_eq!(r.c, "及");
        }
        all.sort_unstable();
        let count = Glyphs::new(&Host::new().env()).unwrap().get(&r.c).unwrap().count();
        assert_eq!(all, (0..count).collect::<Vec<_>>(), "{}", r.c);
        let f = fork(&order);
        assert_ne!(f.taiwan, f.mainland, "{}", r.c);
    }
}

#[test]
fn the_fork_is_the_first_step_that_differs() {
    let f = fork(&mainland("我").unwrap());
    assert_eq!((f.at, f.taiwan, f.mainland), (5, vec![5], vec![6]));
    let f = fork(&mainland("及").unwrap());
    assert_eq!((f.at, f.before, f.mainland), (1, vec![0], vec![1, 2]));
}

#[test]
fn both_orders_are_written_after_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    assert!(!h.text().contains("Mainland China"), "nothing says which picture is which: {}", h.text());
    let c = h.app().run.id().to_string();
    pick(&mut h, false);
    assert_eq!((h.last().correct, h.last().error_type, h.last().note("word")), (Some(false), Some(ErrorType::Order), Some(c.as_str())));
    assert!(h.text().contains("Taiwan: ") && h.text().contains("Mainland China: "), "{}", h.text());
    assert!(h.app().players.as_ref().unwrap().iter().all(|p| p.playing));
    h.settle(20_000.0);
    assert!(h.app().players.as_ref().unwrap().iter().all(|p| p.finished()));
    h.key("Enter");
    pick(&mut h, true);
    assert_eq!(h.last().correct, Some(true));
}
