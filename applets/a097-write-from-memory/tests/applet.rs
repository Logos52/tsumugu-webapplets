use a097_write_from_memory::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::ink::geom;
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

/// The centre line of a stroke, on the pad.
fn stroke(h: &Host, i: usize) -> Vec<[f32; 2]> {
    let g = h.app().quiz.as_ref().unwrap().glyph.clone();
    g.median(i).iter().map(|p| full().apply(*p)).collect()
}
fn next(h: &Host) -> usize {
    h.app().quiz.as_ref().unwrap().next()
}
/// Writes the stroke that comes next.
fn write_one(h: &mut Host) {
    let pts = stroke(h, next(h));
    h.draw("pad", &pts);
}
fn write_rest(h: &mut Host) {
    while h.state() != "complete" {
        write_one(h);
    }
}
/// A short line in a corner, which is no stroke of any character.
fn wrong(h: &mut Host) {
    h.draw("pad", &[[20.0, 1000.0], [60.0, 1004.0], [110.0, 996.0]]);
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if n == 1 {
            wrong(h);
            h.wait(500.0);
        }
        if n == 2 {
            h.click("Show the next stroke");
            h.wait(1200.0);
        }
        write_rest(h);
        h.wait(300.0);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// Only the grid and the learner's own strokes are drawn, never the character.
#[test]
fn no_outline_is_shown() {
    let mut h = Host::new();
    h.click("Start");
    let empty = h.canvas("pad").ops.len();
    let cell = ts_kit::pad::grid(ts_kit::ink::grid::GridKind::Tian, 0.0, 0.0, ts_kit::pad::SIDE);
    assert_eq!(empty, cell.len());
    let c = h.app().item().c.clone();
    let before = h.text();
    assert!(!before.contains(&c), "{c} is on the screen: {before}");
    write_one(&mut h);
    h.wait(400.0);
    assert_eq!(h.canvas("pad").ops.len(), empty + 1, "one stroke was written");
}

#[test]
fn two_misses_show_only_the_next_stroke() {
    let mut h = Host::new();
    h.click("Start");
    write_one(&mut h);
    h.wait(400.0);
    let before = h.canvas("pad").ops.len();
    wrong(&mut h);
    assert_eq!(h.state(), "mistake");
    h.wait(600.0);
    assert_eq!(h.canvas("pad").ops.len(), before, "nothing is shown after the first miss");
    wrong(&mut h);
    assert_eq!(h.state(), "hint");
    h.wait(600.0);
    // The stroke to write, pale and then in colour. Nothing else of the character.
    assert_eq!(h.canvas("pad").ops.len(), before + 2);
    h.wait(1500.0);
    assert_eq!(h.canvas("pad").ops.len(), before, "the hint goes away again");
}

#[test]
fn strokes_are_graded_and_logged() {
    let mut h = Host::new();
    h.click("Start");
    write_one(&mut h);
    wrong(&mut h);
    write_rest(&mut h);
    let r = h.last().clone();
    let strokes = r.detail.as_ref().unwrap()["strokes"].as_array().unwrap().clone();
    assert_eq!(strokes.len(), h.app().quiz.as_ref().unwrap().glyph.count());
    assert_eq!(strokes[1]["wrong"], json!(["shape"]));
    assert_eq!(strokes[0].get("wrong"), None);
    assert_eq!(r.correct, Some(true), "no stroke had to be shown");
    assert_eq!(r.error_type, Some(ErrorType::Shape));
    h.key("Enter");
    h.click("Show the next stroke");
    write_rest(&mut h);
    assert_eq!(h.last().correct, Some(false), "a stroke was shown");
    assert_eq!(h.last().hints_used, Some(1));
    assert_eq!(h.results().len(), 2, "one result for each character");
}

#[test]
fn a_stroke_drawn_backwards_is_a_direction_error() {
    let mut h = Host::new();
    h.click("Start");
    let mut pts = stroke(&h, 0);
    while geom::length(&pts) < 250.0 {
        write_one(&mut h);
        pts = stroke(&h, next(&h));
    }
    pts.reverse();
    h.draw("pad", &pts);
    assert_eq!(h.state(), "mistake");
    assert!(h.said().contains("other way") || h.said().contains("first"), "{}", h.said());
}

#[test]
fn a_character_outside_the_practice_set_is_fetched() {
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "1", "hanzi": "龜", "zhuyin": "ㄍㄨㄟ", "gloss": "turtle" }
    ]}}));
    h.click("Start");
    assert!(h.app().quiz.is_some(), "the strokes of 龜 arrived");
    write_rest(&mut h);
    h.key("Enter");
    assert_eq!(h.state(), "done");
}

#[test]
fn a_reload_keeps_the_strokes() {
    let mut h = Host::new();
    h.click("Start");
    write_one(&mut h);
    wrong(&mut h);
    let (item, done) = (h.app().item().clone(), h.app().quiz.as_ref().unwrap().written());
    h.reload();
    assert_eq!(h.app().item(), &item);
    assert_eq!(h.app().quiz.as_ref().unwrap().written(), done);
    assert_eq!(h.state(), "mistake");
}

/// The arrow keys, Space and Enter are enough to write a stroke.
#[test]
fn a_stroke_with_the_keyboard() {
    let mut h = Host::new();
    h.click("Start");
    h.focus("pad");
    let pts = geom::resample(&stroke(&h, 0), 8);
    let pen = |h: &Host| -> Vec<f32> { h.attr("pad", "data-pen").unwrap().split(',').map(|n| n.parse().unwrap()).collect() };
    for p in &pts {
        for (axis, less, more) in [(0, "ArrowLeft", "ArrowRight"), (1, "ArrowUp", "ArrowDown")] {
            while (pen(&h)[axis] - p[axis]).abs() > 16.0 {
                let key = if pen(&h)[axis] > p[axis] { less } else { more };
                h.key(key);
            }
        }
        h.key(" ");
    }
    h.key("Enter");
    assert_eq!(next(&h), 1, "{}", h.said());
}

#[test]
fn the_play_button_needs_a_recording() {
    let has = |h: &TestHost<App>| h.controls().iter().any(|c| c == "Play the word");
    let mut h = TestHost::<App>::with(ts_kit::host::unrecorded());
    h.click("Start");
    assert!(!has(&h));
    assert!(h.played.is_empty());
    let mut h = TestHost::<App>::with(ts_kit::host::recorded(24));
    h.click("Start");
    assert!(has(&h));
    assert_eq!(h.played.len(), 1);
}
