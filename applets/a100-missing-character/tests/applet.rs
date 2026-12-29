use a100_missing_character::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn quiz(h: &Host) -> &Quiz {
    h.app().quiz.as_ref().unwrap()
}
fn write_one(h: &mut Host) {
    let (g, i) = (quiz(h).glyph.clone(), quiz(h).next());
    let pts: Vec<[f32; 2]> = g.median(i).iter().map(|p| full().apply(*p)).collect();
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
fn there_are_plenty_and_each_character_stands_once_in_its_sentence() {
    let h = Host::new();
    let glyphs = Glyphs::new(&h.env()).unwrap();
    let all = possible(&h.env(), &h.app().sentences, &glyphs);
    assert!(all.len() > 150, "{}", all.len());
    for i in &all {
        let s = h.app().sentences.iter().find(|s| s.id == i.sentence).unwrap();
        let whole: String = s.t.iter().map(|t| t.w.as_str()).collect();
        assert_eq!(whole.matches(&i.c).count(), 1, "{} in {whole}", i.c);
        assert_eq!(s.t[i.at].w.chars().nth(i.place).map(String::from).as_ref(), Some(&i.c));
    }
}

#[test]
fn the_character_is_hidden_until_it_is_written() {
    let mut h = Host::new();
    h.click("Start");
    let (c, id) = (h.app().item().c.clone(), h.app().item().sentence.clone());
    let en = h.app().sentences.iter().find(|s| s.id == id).unwrap().en.clone();
    assert!(!h.text().contains(&c), "{c} is on the screen: {}", h.text());
    assert!(h.text().contains(&en), "the English sentence is there");
    write_one(&mut h);
    write_rest(&mut h);
    assert!(h.text().contains(&c), "{c} stands in its gap now");
    assert!(h.has_id("play"));
    let r = h.last().clone();
    assert_eq!((r.correct, r.note("word"), r.note("sentence")), (Some(true), Some(c.as_str()), Some(id.as_str())));
}

#[test]
fn a_shown_stroke_counts_and_the_sentence_comes_back() {
    let mut h = Host::new();
    h.click("Start");
    h.click("Show the next stroke");
    write_rest(&mut h);
    assert_eq!((h.last().correct, h.last().hints_used), (Some(false), Some(1)));
    let id = h.app().item().sentence.clone();
    let en = h.app().sentences.iter().find(|s| s.id == id).unwrap().en.clone();
    h.key("Enter");
    while h.state() != "done" {
        write_rest(&mut h);
        h.key("Enter");
    }
    assert!(h.text().contains(&en), "{}", h.text());
}
