use a048_matching_columns::board::{BOARDS, PAIRS};
use a048_matching_columns::*;
use std::collections::BTreeSet;
use ts_kit::host::{TestHost, list_of, shared_checks_with};
use ts_kit::packs::BookPack;
use ts_kit::prelude::*;

type Host = TestHost<App>;

const ROUND: usize = PAIRS * BOARDS;

fn lesson(n: u8, seed: u32) -> Host {
    Host::with(json!({ "seed": seed, "options": { "lesson": n } }))
}

fn sounds(n: u8, seed: u32) -> Host {
    Host::with(json!({ "seed": seed, "options": { "lesson": n, "match": "sounds" } }))
}

fn word(h: &mut Host, i: usize) {
    h.click_id(&format!("word-{i}"));
}

fn partner(h: &mut Host, i: usize) {
    h.click_id(&format!("partner-{i}"));
}

fn pair(h: &mut Host, i: usize) {
    word(h, i);
    partner(h, i);
}

fn left(h: &Host) -> Vec<usize> {
    h.app().board().left.clone()
}

fn finish(h: &mut Host) {
    while h.state() != "done" {
        for i in left(h) {
            pair(h, i);
        }
        h.click_id("next");
    }
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..BOARDS {
        let of = left(h);
        match n {
            0 => {
                word(h, of[0]);
                h.settle(3000.0);
                partner(h, of[1]);
                h.settle(3000.0);
                partner(h, of[0]);
                word(h, of[0]);
                h.settle(3000.0);
                for i in &of[1..] {
                    pair(h, *i);
                    h.settle(3000.0);
                }
                h.click_id("next");
            }
            _ => {
                let right = h.app().board().right.clone();
                for (row, i) in of.iter().enumerate() {
                    let at = right.iter().position(|r| r == i).unwrap();
                    h.key(&(row + 1).to_string());
                    h.key(&((at + 1 + PAIRS) % 10).to_string());
                }
                h.settle(3000.0);
                h.key("Enter");
            }
        }
    }
    let row = h.controls().into_iter().find(|c| c.starts_with("Play ")).unwrap();
    h.click(&row);
    h.settle(3000.0);
    h.click("Practice again");
}

#[test]
fn shared() {
    shared_checks_with::<App>(json!({ "seed": 7 }), play);
}

#[test]
fn the_steps_with_sounds() {
    let mut h = Host::with(json!({ "seed": 7 }));
    h.set("Words from", "2");
    h.click("Sounds and words");
    h.click("Start");
    for i in left(&h) {
        word(&mut h, i);
        h.settle(3000.0);
        if i == left(&h)[0] {
            let other = left(&h)[1];
            partner(&mut h, other);
            h.settle(3000.0);
            word(&mut h, i);
            h.settle(3000.0);
        }
        partner(&mut h, i);
        h.settle(3000.0);
    }
    h.click_id("next");
    h.keep("play-sounds");
}

#[test]
fn every_lesson_gives_three_boards_of_pairs_that_cannot_be_mixed_up() {
    let book: BookPack = lesson(1, 1).env().pack("book1").unwrap();
    assert_eq!(book.lessons.len(), 15);
    for n in 0..=15 {
        for seed in 1..=12 {
            let mut h = lesson(n, seed);
            h.click("Start");
            let round = h.app().round.clone();
            assert_eq!(round.boards.len(), BOARDS, "lesson {n}, seed {seed}");
            assert_eq!(round.words.iter().map(|w| &w.w).collect::<BTreeSet<_>>().len(), ROUND);
            for b in &round.boards {
                assert_eq!(b.left.len(), PAIRS);
                assert_eq!(b.left.iter().collect::<BTreeSet<_>>(), b.right.iter().collect::<BTreeSet<_>>());
                for (at, i) in b.left.iter().enumerate() {
                    for j in &b.left[at + 1..] {
                        let (x, y) = (&round.words[*i], &round.words[*j]);
                        assert!(!book::too_near(&book, x, y), "{} and {}", x.w, y.w);
                    }
                }
            }
        }
    }
}

#[test]
fn every_word_of_book_one_has_a_recording() {
    for n in 1..=15 {
        let h = lesson(n, 1);
        let env = h.env();
        let all = book::words(&env, &env.pack("book1").unwrap(), n);
        assert!(all.len() >= 30, "lesson {n}: {}", all.len());
        for w in all {
            assert!(env.clip_word(&w).is_some(), "{}", w.w);
        }
    }
}

#[test]
fn a_pair_can_start_on_either_side_and_a_word_is_heard_when_it_is_pressed() {
    let mut h = lesson(1, 3);
    h.click("Start");
    let of = left(&h);
    let said = h.played.len();
    word(&mut h, of[0]);
    assert_eq!((h.state(), h.played.len()), ("choosing", said + 1));
    assert_eq!(h.attr(&format!("word-{}", of[0]), "aria-pressed").as_deref(), Some("true"));
    partner(&mut h, of[0]);
    assert_eq!((h.last().correct, h.results().len()), (Some(true), 1));
    assert!(h.attr(&format!("word-{}", of[0]), "disabled").is_some() && h.attr(&format!("partner-{}", of[0]), "disabled").is_some());

    partner(&mut h, of[1]);
    assert_eq!(h.played.len(), said + 1, "a meaning has no sound");
    word(&mut h, of[1]);
    assert_eq!((h.results().len(), h.played.len()), (2, said + 2));
}

#[test]
fn another_tile_on_the_same_side_is_chosen_instead_and_the_same_one_is_let_go() {
    let mut h = lesson(1, 4);
    h.click("Start");
    let of = left(&h);
    partner(&mut h, of[0]);
    partner(&mut h, of[1]);
    assert_eq!(h.app().held, Some((false, of[1])));
    partner(&mut h, of[1]);
    assert_eq!(h.app().held, None);
    assert!(h.results().is_empty());
}

#[test]
fn a_wrong_pair_tells_the_meaning_and_the_word_is_looked_at_again() {
    let mut h = lesson(5, 5);
    h.click("Start");
    let of = left(&h);
    let (a, b) = (h.app().round.words[of[0]].clone(), h.app().round.words[of[1]].clone());
    word(&mut h, of[0]);
    partner(&mut h, of[1]);
    assert_eq!((h.state(), h.results().len()), ("feedback", 0));
    assert!(
        h.shows("Not a pair") && h.shows(&format!("goes with “{}”.", a.en)) && h.attr(&format!("word-{}", of[0]), "disabled").is_none()
    );
    pair(&mut h, of[0]);
    assert!(!h.shows("Not a pair"));
    let r = h.last().clone();
    assert_eq!(
        (r.correct, r.error_type, r.note("word"), r.note("chosen")),
        (Some(false), Some(ErrorType::Meaning), Some(&*a.w), Some(&*b.w))
    );
    finish(&mut h);
    assert!(h.shows("1 to look at again") && h.shows(&a.w) && !h.shows(&b.w));
    h.click("Practice again");
    assert!(h.app().round.words[..PAIRS].iter().any(|w| w.w == a.w), "a missed word is in the first board of the next round");
}

#[test]
fn another_lesson_can_be_chosen_after_a_round() {
    let mut h = lesson(3, 2);
    h.click("Start");
    let first = left(&h)[0];
    let missed = h.app().round.words[first].w.clone();
    let other = left(&h)[1];
    word(&mut h, first);
    partner(&mut h, other);
    finish(&mut h);
    h.set("Words from", "4");
    assert!(h.shows(&missed) && h.shows("Buy things and ask what they cost"));
    h.click("Start");
    assert!(h.app().round.words.iter().all(|w| w.lesson.is_some_and(|l| l.lesson == 4)));
}

#[test]
fn a_finished_board_shows_every_word_beside_its_partner() {
    let mut h = lesson(5, 5);
    h.click("Start");
    let of = left(&h);
    let rows = |h: &Host| {
        let (all, round) = (h.text(), &h.app().round);
        let row = |i: &usize| all.find(&round.words[*i].en).unwrap();
        let mut rows = of.clone();
        rows.sort_by_key(row);
        rows
    };
    assert_ne!(rows(&h), of);
    of.iter().for_each(|i| pair(&mut h, *i));
    assert_eq!(rows(&h), of);
}

#[test]
fn the_words_can_be_changed_during_a_round_and_the_kind_after_one() {
    let mut h = lesson(5, 5);
    h.click("Start");
    let first = left(&h)[0];
    pair(&mut h, first);
    h.click("Change words");
    assert_eq!(h.state(), "idle");
    h.set("Words from", "6");
    h.click("Start");
    assert!(h.app().round.words.iter().all(|w| w.lesson.is_some_and(|l| l.lesson == 6)));
    finish(&mut h);
    h.click("Sounds and words");
    h.click("Practice again");
    assert_ne!(h.last().skill(), Some(Skill::Listen));
    let first = left(&h)[0];
    pair(&mut h, first);
    assert_eq!(h.last().skill(), Some(Skill::Listen));
}

#[test]
fn a_phrase_is_read_in_its_parts() {
    let h = lesson(1, 1);
    let env = h.env();
    let book = env.pack("book1").unwrap();
    let w = book::words(&env, &book, 15).into_iter().find(|w| w.w == "不用了").unwrap();
    assert_eq!(w.parts, ["不用", "了"]);
}

#[test]
fn a_round_without_a_slip_is_all_right() {
    let mut h = lesson(9, 6);
    h.click("Start");
    finish(&mut h);
    assert!(h.shows("All of them right"));
    assert_eq!(h.results().len(), ROUND);
    assert_eq!(h.completes()[0]["right"], json!(ROUND));
    assert_eq!(h.completes()[0]["lesson"], json!(9));
}

#[test]
fn with_sounds_nothing_gives_the_word_away() {
    let mut h = sounds(2, 7);
    h.click("Start");
    let of = left(&h);
    let w = h.app().round.words[of[0]].clone();
    assert!(!h.all_text().contains(&w.en) && !h.all_text().contains(&w.py), "{}", h.all_text());
    let said = h.played.len();
    word(&mut h, of[0]);
    word(&mut h, of[0]);
    assert_eq!(h.played.len(), said + 2, "a sound can be heard again and stays chosen");
    partner(&mut h, of[1]);
    pair(&mut h, of[0]);
    assert_eq!((h.last().correct, h.last().skill()), (Some(false), Some(Skill::Listen)));
    assert!(h.text().contains(&w.en));
}

#[test]
fn the_sounds_of_a_round_are_loaded_before_it_starts() {
    let mut h = sounds(6, 8);
    let wanted: BTreeSet<String> = h.app().next.clips(&h.env()).into_iter().map(|c| c.url).collect();
    assert_eq!(wanted.len(), ROUND);
    h.settle(3000.0);
    h.online(false);
    h.click("Start");
    finish(&mut h);
    assert_eq!(h.results().len(), ROUND);
}

#[test]
fn small_lists_give_smaller_boards_and_one_word_none() {
    let mut h = Host::with(list_of(4, |_| {}));
    h.click("Start");
    assert!((2..=4).contains(&left(&h).len()));
    assert!(Host::with(list_of(1, |_| {})).shows("at least two words"));
}

#[test]
fn the_change_of_tone_of_yi_and_bu_is_written() {
    let h = lesson(3, 1);
    let env = h.env();
    let book = env.pack("book1").unwrap();
    let read = |n: u8, w: &str| {
        let all = book::words(&env, &book, n);
        let w = all.iter().find(|x| x.w == w).unwrap();
        zh::as_said(&w.w, &w.syl).iter().map(Syl::pinyin).collect::<Vec<_>>().join(" ")
    };
    for (n, w, said) in [
        (1, "不客氣", "bú kè qì"),
        (1, "你好", "nǐ hǎo"),
        (3, "一起", "yì qǐ"),
        (3, "好不好", "hǎo bù hǎo"),
        (4, "一共", "yí gòng"),
        (5, "有一點", "yǒu yì diǎn"),
        (7, "等一下", "děng yí xià"),
        (8, "不行", "bù xíng"),
        (11, "不好意思", "bù hǎo yì si"),
        (13, "好久不見", "hǎo jiǔ bú jiàn"),
        (13, "一樣", "yí yàng"),
        (15, "不用了", "bú yòng le"),
    ] {
        assert_eq!(read(n, w), said);
    }
}
