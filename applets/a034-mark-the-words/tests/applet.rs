use a034_mark_the_words::hunts::HUNTS;
use a034_mark_the_words::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn mark(h: &mut Host, skip: usize) {
    let want = h.app().now().1.want.clone();
    for (l, k) in want.into_iter().skip(skip) {
        h.click_id(&format!("w-{l}-{k}"));
    }
}
fn extra(h: &Host) -> (usize, usize) {
    let (_, t) = h.app().now();
    let all = t.p.lines.iter().enumerate().flat_map(|(l, line)| (0..line.t.len()).map(move |k| (l, k)));
    let either: Vec<&str> = t.hunt.either.iter().map(|e| e.1).collect();
    all.into_iter()
        .find(|(l, k)| !t.p.lines[*l].t[*k].is_punct() && !t.want.contains(&(*l, *k)) && !either.contains(&t.p.lines[*l].t[*k].w.as_str()))
        .unwrap()
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            let (l, k) = extra(h);
            h.click_id(&format!("w-{l}-{k}"));
            mark(h, 0);
        } else if n == 2 {
            mark(h, 0);
            let (l, k) = *h.app().now().1.want.first().unwrap();
            h.click_id(&format!("w-{l}-{k}"));
            h.click_id(&format!("w-{l}-{k}"));
        } else {
            mark(h, usize::from(n == 3));
        }
        h.click("Check");
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        mark(h, 0);
        h.click("Check");
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_hunt_finds_its_words() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), HUNTS.len());
    assert!(h.app().all.iter().all(|t| (2..=6).contains(&t.want.len())));
}

#[test]
fn what_can_be_read_either_way_is_not_a_mistake() {
    let h = Host::new();
    let t = h.app().task("when-07");
    let mut item = Item { marked: t.want.clone() };
    let at = t.p.lines[3].t.iter().position(|t| t.w == "時候").unwrap();
    item.marked.insert((3, at));
    assert!(t.judge(&mut item).right);
    let wrong = t.p.lines[3].t.iter().position(|t| t.w == "衣服").unwrap();
    item.marked.insert((3, wrong));
    assert!(!t.judge(&mut item).right && t.head(&item, false).contains("one that does not belong"));
}
