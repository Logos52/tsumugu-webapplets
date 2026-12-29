use a098_listen_and_write::*;
use ts_kit::host::{TestHost, list_of, recorded, shared_checks, unrecorded};
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn stroke(h: &Host, i: usize) -> Vec<[f32; 2]> {
    let g = h.app().quiz.as_ref().unwrap().glyph.clone();
    g.median(i).iter().map(|p| full().apply(*p)).collect()
}
fn write_one(h: &mut Host) {
    let pts = stroke(h, h.app().quiz.as_ref().unwrap().next());
    h.draw("pad", &pts);
}
fn write_character(h: &mut Host) {
    let before = h.results().len();
    while h.results().len() == before {
        write_one(h);
    }
}
fn write_word(h: &mut Host) {
    while h.state() != "complete" {
        write_one(h);
    }
}
fn wrong(h: &mut Host) {
    h.draw("pad", &[[20.0, 1000.0], [60.0, 1004.0], [110.0, 996.0]]);
}
fn lesson(n: u8) -> Host {
    Host::with(json!({ "options": { "lesson": n, "stay": true } }))
}
fn until(h: &mut Host, len: usize) -> bool {
    while h.state() != "done" {
        if h.app().item().w.chars().count() == len {
            return true;
        }
        write_word(h);
        h.key("Enter");
    }
    false
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if h.has_id("meaning") {
            h.click("Show the meaning");
        }
        if n == 1 {
            h.click("Play slowly");
            h.settle(4000.0);
            wrong(h);
            h.wait(500.0);
        }
        if n == 2 {
            h.click("Show the character");
        }
        if n == 3 {
            for _ in 0..3 {
                wrong(h);
                h.settle(3000.0);
            }
            h.click("Write it for me");
        }
        write_word(h);
        h.wait(300.0);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_word_is_heard_and_nothing_on_the_screen_gives_it_away() {
    for n in 1..=15 {
        let mut h = lesson(n);
        h.click("Start");
        while h.state() != "done" {
            let item = h.app().item().clone();
            let (played, w) = (h.played.len(), h.env().word(&item.w).unwrap().clone());
            assert!(played > 0);
            for i in 0..item.w.chars().count() {
                let page = h.all_text();
                for c in item.w.chars().skip(i) {
                    let elsewhere = item.w.chars().take(i).any(|o| o == c);
                    assert!(elsewhere || !page.contains(c), "{c} of {} is on the screen: {page}", item.w);
                }
                assert!(!page.contains(&w.py) && !page.contains(&w.zy));
                write_character(&mut h);
            }
            assert!(h.state() == "complete" && h.shows(&w.en), "{}", h.text());
            h.key("Enter");
        }
    }
}

#[test]
fn every_lesson_has_two_rounds_of_words() {
    for n in 1..=15 {
        let mut h = lesson(n);
        h.click("Start");
        let first: Vec<String> = h.app().run.ids.clone();
        assert_eq!(first.len(), 5, "lesson {n}");
        assert!(first.is_sorted_by_key(|w| w.chars().count()), "short words come first: {first:?}");
        let of: Vec<String> = h.env().lesson_words(n).into_iter().map(|w| w.w).collect();
        assert!(first.iter().all(|w| of.contains(w)), "lesson {n}: {first:?}");
        while h.state() != "done" {
            write_word(&mut h);
            h.key("Enter");
        }
        assert!(h.shows("All of them right"));
        h.click("Practice again");
        assert!(h.app().run.ids.len() == 5 && h.app().run.ids.iter().all(|w| !first.contains(w)), "lesson {n}");
    }
}

#[test]
fn the_meaning_stands_there_when_the_sound_alone_is_not_enough() {
    let mut h = lesson(2);
    h.click("Start");
    assert!(until(&mut h, 1));
    let en = h.env().word(&h.app().item().w.clone()).unwrap().en.clone();
    assert!(h.shows(&en) && !h.has_id("meaning"), "{}", h.text());

    let mut h = lesson(1);
    h.click("Start");
    assert!(until(&mut h, 2));
    let en = h.env().word(&h.app().item().w.clone()).unwrap().en.clone();
    assert!(!h.shows(&en));
    h.click("Show the meaning");
    assert!(h.shows(&en) && !h.has_id("meaning"));

    let env = h.env();
    for w in env.lesson_words(1) {
        let twin = env.met_words().iter().any(|o| o.w != w.w && o.syl == w.syl);
        assert_eq!(is_unclear(&env, &w.w), twin || w.w.chars().count() == 1, "{}", w.w);
    }
}

#[test]
fn each_character_is_logged_and_the_word_is_marked_as_a_whole() {
    let mut h = lesson(1);
    h.click("Start");
    assert!(until(&mut h, 2));
    let (before, item) = (h.results().len(), h.app().item().clone());
    let marks = h.app().run.marks.len();
    wrong(&mut h);
    assert_eq!(h.state(), "mistake");
    write_character(&mut h);
    let first = h.last().clone();
    assert_eq!((first.correct, first.note("word")), (Some(true), Some(item.w.chars().next().unwrap().to_string().as_str())));
    assert_eq!(first.note("in"), Some(item.w.as_str()));
    assert!(h.state() == "writing" && h.app().place() == 1 && h.app().run.marks.len() == marks);
    write_character(&mut h);
    assert_eq!(h.results().len(), before + 2);
    assert_eq!(h.app().run.marks.last(), Some(&Mark::Half));
    assert!(h.shows("Right, with a second try at 1 stroke"), "{}", h.text());
    assert!(h.shows(&format!("Look again at {}.", item.w.chars().next().unwrap())), "{}", h.text());
}

#[test]
fn a_character_that_was_shown_is_traced_and_comes_back() {
    let mut h = lesson(2);
    h.click("Start");
    assert!(until(&mut h, 2));
    let (item, before) = (h.app().item().clone(), h.canvas("pad").ops.len());
    h.click("Show the character");
    let strokes = h.app().quiz.as_ref().unwrap().glyph.count();
    assert_eq!((h.state(), h.canvas("pad").ops.len()), ("hint", before + strokes));
    write_character(&mut h);
    assert_eq!((h.last().correct, h.last().hints_used), (Some(false), Some(1)));
    assert_eq!(h.state(), "writing", "the next character is hidden again");
    write_word(&mut h);
    assert_eq!(h.app().run.marks.last(), Some(&Mark::Wrong));
    assert!(h.shows(&format!("{strokes} strokes to practice again")), "{}", h.text());
    h.key("Enter");
    while h.state() != "done" {
        write_word(&mut h);
        h.key("Enter");
    }
    assert!(h.shows(&item.w));
    h.click("Practice again");
    assert!(h.app().run.ids.contains(&item.w), "a word that went badly is asked again");
}

#[test]
fn the_keyboard_keeps_the_pen_from_one_character_to_the_next() {
    let mut h = lesson(1);
    h.click("Start");
    assert!(until(&mut h, 2));
    h.focus("pad");
    h.key("ArrowLeft");
    write_character(&mut h);
    assert_eq!((h.app().place(), h.attr("pad", "data-pen")), (1, Some("512,512".to_string())));
}

#[test]
fn a_reload_keeps_the_characters_that_are_written() {
    let mut h = lesson(3);
    h.click("Start");
    assert!(until(&mut h, 2));
    write_character(&mut h);
    write_one(&mut h);
    h.click("Show the character");
    let (item, quiz) = (h.app().item().clone(), h.app().quiz.as_ref().unwrap().written());
    h.reload();
    assert_eq!((h.app().item(), h.app().place(), h.app().seen), (&item, 1, true));
    assert_eq!(h.app().quiz.as_ref().unwrap().written(), quiz);
    write_word(&mut h);
    h.reload();
    assert!(h.state() == "complete" && h.app().quiz.as_ref().unwrap().done());
}

#[test]
fn only_words_with_a_recording_and_strokes_are_asked() {
    let h = Host::with(unrecorded());
    assert!(h.shows("nothing to listen to") && !h.controls().contains(&"Start".to_string()));
    let mut h = Host::with(recorded(24));
    h.click("Start");
    assert!(h.app().items.iter().all(|i| i.w.chars().count() <= 3));
    let mut h = Host::with(list_of(1, |_| {}));
    h.click("Start");
    assert_eq!(h.app().run.ids.len(), 1);
}
