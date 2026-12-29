use a092_brush_canvas::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn sweep(h: &mut Host, y: f32) {
    let pts: Vec<Pt> = (0..20).map(|i| [160.0 + i as f32 * 34.0, y + i as f32 * 2.0]).collect();
    h.draw("pad", &pts);
}
fn play(h: &mut Host) {
    sweep(h, 300.0);
    sweep(h, 500.0);
    h.click("Undo");
    h.click("Thick");
    sweep(h, 560.0);
    let c = h.app().chars[0].c.clone();
    h.click_id(&format!("c-{c}"));
    h.click("Soaks up the ink");
    h.settle(9000.0);
    sweep(h, 760.0);
    h.settle(9000.0);
    h.click("New sheet");
    h.click("Undo");
    h.settle(9000.0);
    h.type_into("Or type your own", "水");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn ink_spreads_on_paper_that_soaks_and_undo_takes_it_back() {
    let mut h = Host::new();
    h.click("Soaks up the ink");
    let black = |h: &Host| h.app().paper.dots().iter().filter(|d| **d > 40).count();
    sweep(&mut h, 300.0);
    let at_first = black(&h);
    h.settle(9000.0);
    let dry = black(&h);
    assert!(at_first > 500 && dry as f32 > at_first as f32 * 1.1, "{at_first} {dry}");
    assert!(!h.app().paper.is_wet());
    sweep(&mut h, 600.0);
    h.settle(9000.0);
    assert!(black(&h) > dry * 3 / 2);
    h.click("Undo");
    assert!(black(&h).abs_diff(dry) < 20, "{} {dry}", black(&h));
    h.click("Smooth");
    assert_eq!(h.app().sheet.lines.len(), 1);
}

#[test]
fn a_new_sheet_can_be_taken_back() {
    let mut h = Host::new();
    sweep(&mut h, 300.0);
    sweep(&mut h, 500.0);
    h.click("New sheet");
    assert_eq!((h.state(), h.app().sheet.lines.len()), ("idle", 0));
    h.click("Undo");
    assert_eq!((h.state(), h.app().sheet.lines.len()), ("inked", 2));
}

#[test]
fn a_simplified_character_is_not_put_behind_the_sheet() {
    let mut h = Host::new();
    h.type_into("Or type your own", "马");
    assert_eq!(h.app().sheet.behind, None);
    assert!(h.text().contains("Simplified"));
    h.type_into("Or type your own", "馬");
    assert_eq!(h.app().sheet.behind.as_deref(), Some("馬"));
}
