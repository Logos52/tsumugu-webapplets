use a097_write_from_memory::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::ink::geom;
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn stroke(h: &Host, i: usize) -> Vec<[f32; 2]> {
    let g = h.app().quiz.as_ref().unwrap().glyph.clone();
    g.median(i).iter().map(|p| full().apply(*p)).collect()
}
fn next(h: &Host) -> usize {
    h.app().quiz.as_ref().unwrap().next()
}

fn write_one(h: &mut Host) {
    let pts = stroke(h, next(h));
    h.draw("pad", &pts);
}
fn write_rest(h: &mut Host) {
    while h.state() != "complete" {
        write_one(h);
    }
}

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
    let written = h.app().item().c.clone();
    let around = h.app().item().word.clone();
    assert_eq!(r.note("word"), Some(written.as_str()), "handwriting is logged by character");
    assert_eq!(r.note("in"), Some(around.as_str()), "the word around the character is kept");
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
    write_one(&mut h);
    wrong(&mut h);
    let written = h.app().quiz.as_ref().unwrap().written();
    h.reload();
    assert_eq!(h.app().quiz.as_ref().unwrap().written(), written, "the strokes of 龜 arrive after the reload");
    write_rest(&mut h);
    h.reload();
    assert!(h.state() == "complete" && h.app().quiz.as_ref().unwrap().done());
    h.key("Enter");
    assert_eq!(h.state(), "done");
}

fn own_words(of: &[(&str, &str)]) -> Value {
    let item =
        |(i, (w, zy)): (usize, &(&str, &str))| json!({ "id": i.to_string(), "hanzi": w, "zhuyin": zy, "gloss": format!("meaning {i}") });
    json!({ "vocab": { "version": 1, "source": "student", "items": of.iter().enumerate().map(item).collect::<Vec<_>>() } })
}

#[test]
fn a_second_round_without_a_connection_asks_only_what_is_loaded() {
    let own = own_words(&[
        ("龜", "ㄍㄨㄟ"),
        ("乙", "ㄧˇ"),
        ("丁", "ㄉㄧㄥ"),
        ("乃", "ㄋㄞˇ"),
        ("刁", "ㄉㄧㄠ"),
        ("丐", "ㄍㄞˋ"),
        ("丑", "ㄔㄡˇ"),
        ("井", "ㄐㄧㄥˇ"),
        ("仇", "ㄔㄡˊ"),
        ("勺", "ㄕㄠˊ"),
        ("匕", "ㄅㄧˇ"),
        ("叉", "ㄔㄚ"),
        ("弓", "ㄍㄨㄥ"),
        ("戈", "ㄍㄜ"),
    ]);
    let mut h = Host::with(own);
    h.click("Start");
    let first: Vec<String> = h.app().items.iter().map(|t| t.c.clone()).collect();
    h.online(false);
    for _ in 0..first.len() {
        write_rest(&mut h);
        h.key("Enter");
    }
    h.click("Practice again");
    assert_eq!(h.state(), "writing", "{:?}", h.errors());
    assert!(!h.app().items.is_empty() && h.app().items.iter().all(|t| first.contains(&t.c)), "{:?}", h.app().items);
    write_rest(&mut h);
}

#[test]
fn it_says_when_the_strokes_cannot_be_loaded() {
    let mut closed = Host::with(own_words(&[("龜", "ㄍㄨㄟ")]));
    closed.online(false);
    closed.reload();
    assert_eq!(closed.state(), "error");
    assert!(closed.text().contains("there is no connection"), "{}", closed.text());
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

#[test]
fn a_stroke_that_does_not_work_out_can_be_left_to_the_applet() {
    let mut h = Host::new();
    h.click("Start");
    h.settle(3000.0);
    for _ in 0..3 {
        assert!(!h.has_id("draw"));
        wrong(&mut h);
        h.settle(3000.0);
    }
    h.click("Write it for me");
    assert_eq!(next(&h), 1);
    assert!(!h.has_id("draw"), "the next stroke is the learner's again");
    write_rest(&mut h);
    assert_eq!(h.last().correct, Some(false));
}
