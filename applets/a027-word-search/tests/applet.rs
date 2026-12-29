use a027_word_search::grid::{self, SIDE};
use a027_word_search::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn at(k: usize) -> [f32; 2] {
    [(k % SIDE) as f32 * 100.0 + 50.0, (k / SIDE) as f32 * 100.0 + 50.0]
}
fn place(h: &Host, i: usize) -> Vec<usize> {
    h.app().grid.places[i].clone()
}
fn slide(h: &mut Host, i: usize) {
    let path: Vec<[f32; 2]> = place(h, i).into_iter().map(at).collect();
    h.draw("grid", &path);
}
fn tap(h: &mut Host, k: usize) {
    h.draw("grid", &[at(k)]);
}
fn lesson(n: u8, seed: u64) -> Host {
    Host::with(json!({ "seed": seed, "options": { "lesson": n } }))
}

fn play(h: &mut Host) {
    h.click("Start");
    let n = h.app().words.len();
    for i in 0..n {
        let of = place(h, i);
        match i % 4 {
            0 => slide(h, i),
            1 => {
                tap(h, of[0]);
                tap(h, *of.last().unwrap());
            }
            2 => h.key("h"),
            _ => {
                let back: Vec<[f32; 2]> = of.iter().rev().map(|k| at(*k)).collect();
                h.draw("grid", &back);
            }
        }
    }
    h.wait(300.0);
    h.click_id("next");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_word_lies_in_the_grid_across_or_down() {
    for n in 1..=15 {
        for seed in 0..4 {
            let mut h = lesson(n, seed);
            h.click("Start");
            let a = h.app();
            assert!(a.words.len() >= 5, "lesson {n}: {}", a.words.len());
            assert!(a.grid.is_whole(&a.words));
            for (p, w) in a.grid.places.iter().zip(&a.words) {
                assert_eq!(grid::line(p[0], *p.last().unwrap()), *p, "{}", w.w);
                assert!(p.windows(2).all(|k| k[1] > k[0]), "{} is written backwards", w.w);
            }
        }
    }
}

#[test]
fn the_words_wait_until_they_are_found() {
    let mut h = lesson(5, 1);
    h.click("Start");
    let words: Vec<Word> = h.app().words.clone();
    for (i, w) in words.iter().enumerate() {
        assert!(h.all_text().contains(&w.en), "{}", w.en);
        assert!(!h.text().contains(&w.w), "{} is there before it is found", w.w);
        slide(&mut h, i);
        assert!(h.text().contains(&w.w));
        assert_eq!(h.last().correct, Some(true));
    }
    assert_eq!(h.state(), "told");
}

#[test]
fn a_wrong_line_costs_nothing_and_a_shown_word_comes_back_at_the_end() {
    let mut h = lesson(3, 2);
    h.click("Start");
    h.draw("grid", &[at(0), at(6)]);
    assert!(h.results().is_empty() && h.app().miss.len() == SIDE);
    assert!(h.text().contains("Not one of the words"));
    h.click_id("show");
    assert_eq!((h.last().correct, h.app().shown.len()), (Some(false), 1));
    let w = h.app().words[0].w.clone();
    for i in 1..h.app().words.len() {
        slide(&mut h, i);
    }
    h.click_id("next");
    assert_eq!(h.state(), "done");
    assert!(h.text().contains(&w));
}

#[test]
fn the_keyboard_finds_a_word() {
    let mut h = lesson(1, 3);
    h.click("Start");
    h.focus("grid");
    let of = place(&h, 0);
    let mut here = 0;
    let mut go = |h: &mut Host, to: usize| {
        while here / SIDE < to / SIDE {
            h.key("ArrowDown");
            here += SIDE;
        }
        while here / SIDE > to / SIDE {
            h.key("ArrowUp");
            here -= SIDE;
        }
        while here < to {
            h.key("ArrowRight");
            here += 1;
        }
        while here > to {
            h.key("ArrowLeft");
            here -= 1;
        }
        h.key("Enter");
    };
    go(&mut h, of[0]);
    go(&mut h, *of.last().unwrap());
    assert_eq!(h.app().found, [0]);
}
