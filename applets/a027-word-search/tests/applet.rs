use a027_word_search::grid::*;
use a027_word_search::words::*;
use a027_word_search::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn card(h: &Host) -> Card {
    h.app().word().unwrap().clone()
}
/// The characters of the bank in the order they are shown.
fn mixed(h: &Host) -> String {
    let w: Vec<char> = card(h).w.chars().collect();
    h.app().item.tiles.bank.iter().map(|i| w[*i]).collect()
}
fn in_order(h: &mut Host) {
    for i in h.app().item.tiles.row.len()..card(h).len() {
        h.click_id(&format!("tile-{i}"));
    }
}
/// A browser shows a change, and moves the focus, with the next frame.
const FRAME: f64 = 60.0;

fn play_order(h: &mut Host) {
    h.click("Put in order");
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let len = card(h).len();
        match n {
            // The wrong way round, then right.
            1 => {
                for i in (0..len).rev() {
                    h.click_id(&format!("tile-{i}"));
                }
                h.wait(1300.0);
                in_order(h);
            }
            // Every character with the number keys.
            2 => {
                for i in 0..len {
                    let at = h.app().item.tiles.bank.iter().position(|x| *x == i).unwrap() + 1;
                    h.key(&at.to_string());
                    h.wait(FRAME);
                }
            }
            // By dragging, with the first one put down and taken back.
            3 => {
                h.drag("0", "row", 0);
                h.wait(FRAME);
                h.click_id("tile-0");
                for i in 0..len {
                    h.wait(FRAME);
                    h.drag(&i.to_string(), "row", i);
                }
            }
            4 => {
                h.click("Place the next one");
                in_order(h);
                h.wait(1500.0);
                h.click("Play the word");
                h.wait(1500.0);
                // The play button has the focus now, so Enter would play the word again.
                h.click("Next");
                h.wait(FRAME);
                continue;
            }
            _ => in_order(h),
        }
        h.wait(1500.0);
        h.key("Enter");
        h.wait(FRAME);
    }
}

fn mid(i: usize) -> [f32; 2] {
    [(i % SIDE) as f32 * 100.0 + 50.0, (i / SIDE) as f32 * 100.0 + 50.0]
}
fn draw(h: &mut Host, a: usize, b: usize) {
    let (p, q) = (mid(a), mid(b));
    let pts: Vec<[f32; 2]> = (0..=8).map(|k| k as f32 / 8.0).map(|t| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]).collect();
    h.draw("draw", &pts);
}
fn ends(h: &Host, i: usize) -> (usize, usize) {
    let p = &h.app().grid.words[i];
    (p.at, p.end())
}
/// Goes to a square with the arrow keys.
fn walk(h: &mut Host, to: usize) {
    loop {
        let at: usize = h.focused().and_then(|f| f.strip_prefix("sq-")).expect("a square has the focus").parse().unwrap();
        let key = match (at % SIDE, at / SIDE, to % SIDE, to / SIDE) {
            (x, _, tx, _) if x < tx => "ArrowRight",
            (x, _, tx, _) if x > tx => "ArrowLeft",
            (_, y, _, ty) if y < ty => "ArrowDown",
            (_, y, _, ty) if y > ty => "ArrowUp",
            _ => return,
        };
        h.key(key);
        h.wait(FRAME);
    }
}
/// Two squares in a row that hold no word that is asked for.
fn nothing(h: &Host) -> (usize, usize) {
    (0..SQUARES).filter(|a| a % SIDE < SIDE - 1).map(|a| (a, a + 1)).find(|(a, b)| h.app().grid.between(*a, *b).is_none()).unwrap()
}

/// Draws over words, presses their ends, and uses the keyboard alone.
fn play_search(h: &mut Host) {
    h.click("Find in a square");
    h.click("Start");
    h.wait(FRAME);
    for i in 0..h.app().grid.words.len() {
        let (a, b) = ends(h, i);
        match i {
            0 => {
                walk(h, a);
                h.key("Enter");
                h.wait(FRAME);
                walk(h, b);
                h.key("Enter");
            }
            1 => {
                let (x, y) = nothing(h);
                draw(h, x, y);
                draw(h, a, b);
            }
            2 => {
                h.click_id(&format!("sq-{a}"));
                h.click_id(&format!("sq-{b}"));
            }
            3 => {
                h.click("Show a first character");
                let (a, b) = h.app().grid.words.iter().find(|p| p.hinted).map(|p| (p.at, p.end())).unwrap();
                draw(h, b, a);
            }
            _ => draw(h, a, b),
        }
        h.wait(1500.0);
    }
    h.key("Enter");
}

#[test]
fn shared() {
    shared_checks::<App>(play_order);
}

#[test]
fn the_search_is_played_to_the_end() {
    let mut h = Host::new();
    play_search(&mut h);
    assert_eq!(h.state(), "done");
    assert_eq!(h.completes().len(), 1);
    assert_eq!(h.completes()[0]["items"], 6);
    h.keep("play-search");
}

fn list(words: &[(&str, &str, &str)]) -> Value {
    let items: Vec<Value> = words.iter().map(|(w, zy, en)| json!({ "id": w, "hanzi": w, "zhuyin": zy, "gloss": en })).collect();
    json!({ "vocab": { "version": 1, "source": "student", "items": items } })
}

#[test]
fn scramble_mode_reorders_the_characters_of_one_word() {
    let mut h = Host::with(list(&[("圖書館", "ㄊㄨˊ ㄕㄨ ㄍㄨㄢˇ", "library")]));
    h.click("Start");
    while card(&h).w != "圖書館" {
        in_order(&mut h);
        h.key("Enter");
    }
    assert!(h.shows("library") && !h.shows("圖書館"));
    let m = mixed(&h);
    assert_ne!(m, "圖書館");
    let sorted = |s: &str| s.chars().collect::<BTreeSet<char>>();
    assert_eq!(sorted(&m), sorted("圖書館"));
    for c in ["圖", "書", "館"] {
        assert_eq!(h.state(), "playing");
        h.click(c);
    }
    assert_eq!(h.state(), "solved");
    assert!(h.shows("圖書館") && h.shows("library"));
}

/// Every word of the list that can come up: its characters have one order only, and what the
/// learner sees first is never the word itself.
#[test]
fn every_word_is_shown_mixed() {
    let h = Host::new();
    let env = h.env();
    let fit: Vec<&Word> = env.words.iter().filter(|w| can_mix(&env, w)).collect();
    assert!(fit.len() > 180, "{}", fit.len());
    assert!(fit.iter().filter(|w| w.w.chars().count() > 2).count() >= ORDER);
    for w in fit {
        let mut h = Host::with(list(&[(&w.w, &w.zy, &w.en)]));
        h.click("Start");
        while card(&h).w != w.w {
            assert_ne!(mixed(&h), card(&h).w);
            in_order(&mut h);
            h.key("Enter");
            assert_eq!(h.state(), "playing", "{} did not come", w.w);
        }
        assert_ne!(mixed(&h), w.w);
        in_order(&mut h);
        assert_eq!((h.state(), h.last().correct), ("solved", Some(true)), "{}", w.w);
    }
}

#[test]
fn the_applet_is_labelled_filler() {
    let h = Host::new();
    assert!(App::META.note.contains("light filler exercise"));
    assert!(h.shows("light filler exercise"), "the start screen says it");
    let mut h = Host::new();
    h.click("How to play");
    assert!(h.all_text().contains("This is a light filler exercise"));
}

#[test]
fn a_solved_item_emits_a_result() {
    let mut h = Host::new();
    h.click("Start");
    for n in 0..ORDER {
        let c = card(&h);
        assert_eq!(h.results().len(), n);
        in_order(&mut h);
        assert_eq!((h.state(), h.results().len()), ("solved", n + 1));
        let r = h.last();
        assert_eq!((r.item_id.as_str(), r.correct, r.note("word")), (c.id.as_str(), Some(true), Some(c.w.as_str())));
        h.key("Enter");
    }
    assert_eq!((h.state(), h.completes().len()), ("done", 1));

    let mut h = Host::new();
    h.click("Find in a square");
    h.click("Start");
    for i in 0..SEARCH {
        let (a, b) = ends(&h, i);
        draw(&mut h, a, b);
        assert_eq!((h.state(), h.results().len()), ("solved", i + 1));
        assert_eq!(h.last().item_id, h.app().grid.words[i].card.id);
    }
    h.key("Enter");
    assert_eq!((h.state(), h.completes().len()), ("done", 1));
}

#[test]
fn a_wrong_order_keeps_the_right_start_and_gives_one_result_in_the_end() {
    let mut h = Host::with(list(&[("圖書館", "ㄊㄨˊ ㄕㄨ ㄍㄨㄢˇ", "library")]));
    h.click("Start");
    while card(&h).w != "圖書館" {
        in_order(&mut h);
        h.key("Enter");
    }
    let before = h.results().len();
    for c in ["圖", "館", "書"] {
        h.click(c);
    }
    assert_eq!((h.state(), h.results().len()), ("playing", before));
    assert!(h.shows("Only the first character is right"));
    h.wait(1000.0);
    assert_eq!(h.app().item.tiles.row, [0]);
    in_order(&mut h);
    assert_eq!(h.results().len(), before + 1);
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Order)));
}

#[test]
fn a_word_can_be_solved_with_hints_alone() {
    let mut h = Host::new();
    h.click("Start");
    let n = card(&h).len();
    for _ in 0..n {
        h.key("h");
    }
    assert_eq!((h.state(), h.last().hints_used), ("solved", Some(n as u32)));
}

/// 120 squares: the words are where they should be, and no other word of the dictionary can
/// be read in any row or column.
#[test]
fn a_square_holds_its_words_and_no_others() {
    for seed in 0..120 {
        let mut h = Host::with(json!({ "seed": seed, "options": { "mode": "search" } }));
        h.click("Start");
        let g = h.app().grid.clone();
        assert!(g.is_whole());
        assert_eq!(g.words.len(), SEARCH, "seed {seed}");
        assert!(g.words.iter().any(|p| p.down) && g.words.iter().any(|p| !p.down));
        let (c, env) = (g.chars(), h.env());
        let mut found = 0;
        for at in 0..SQUARES {
            for (step, room) in [(1, SIDE - at % SIDE), (SIDE, SIDE - at / SIDE)] {
                for n in 2..=room {
                    let w: String = (0..n).map(|k| c[at + k * step]).collect();
                    if env.lex.contains(&w) {
                        assert!(g.words.iter().any(|p| p.card.w == w && p.at == at), "{w} is in the square of seed {seed}");
                        found += 1;
                    }
                }
            }
        }
        assert_eq!(found, SEARCH);
        for p in &g.words {
            assert!(can_hide(&env, &env.word(&p.card.w).cloned().unwrap_or(Word { w: p.card.w.clone(), ..Word::default() })));
            assert!(h.shows(&p.card.en) && !h.shows(&p.card.w));
        }
    }
}

#[test]
fn a_word_is_found_by_drawing_by_pressing_and_by_keyboard() {
    let mut h = Host::with(json!({ "options": { "mode": "search" } }));
    h.key("Enter");
    let (a, b) = ends(&h, 0);
    draw(&mut h, b, a);
    assert!(h.app().grid.words[0].found, "from the end to the beginning too");
    let (a, b) = ends(&h, 1);
    for i in [a, b] {
        h.draw("draw", &[mid(i)]);
    }
    assert!(h.app().grid.words[1].found);
    h.focus("sq-0");
    let (a, b) = ends(&h, 2);
    walk(&mut h, a);
    h.key("Enter");
    assert_eq!(h.state(), "playing");
    walk(&mut h, b);
    h.key(" ");
    assert!(h.app().grid.words[2].found);
    assert_eq!(h.results().len(), 3);
    // Two squares that hold no word: nothing is scored, and the learner is told.
    let (x, y) = nothing(&h);
    draw(&mut h, x, y);
    assert_eq!((h.state(), h.results().len()), ("playing", 3));
    assert!(h.shows("is not one of the words"));
}

#[test]
fn a_hint_marks_the_first_character_and_counts() {
    let mut h = Host::with(json!({ "options": { "mode": "search" } }));
    h.click("Start");
    h.key("h");
    let (a, b) = ends(&h, 0);
    assert!(h.attr(&format!("sq-{a}"), "class").unwrap().contains("hint"));
    draw(&mut h, a, b);
    assert_eq!((h.last().correct, h.last().hints_used), (Some(true), Some(1)));
}

#[test]
fn a_list_without_longer_words_is_filled_from_the_dictionary() {
    let one = list(&[("買", "ㄇㄞˇ", "to buy")]);
    let mut h = Host::with(one.clone());
    h.click("Start");
    assert_eq!(h.app().cards.len(), ORDER);
    let mut h = Host::with(one);
    h.click("Find in a square");
    h.click("Start");
    assert_eq!(h.app().grid.words.len(), SEARCH);
}

#[test]
fn a_reload_keeps_the_word_and_the_square() {
    let mut h = Host::new();
    h.click("Start");
    for i in (0..card(&h).len()).rev() {
        h.click_id(&format!("tile-{i}"));
    }
    // Closed while the wrong order is on the screen.
    let bank = h.app().item.tiles.bank.clone();
    h.reload();
    assert_eq!((h.app().item.tiles.bank.clone(), h.app().item.tiles.left() > 0), (bank, true));
    in_order(&mut h);
    assert_eq!(h.state(), "solved");
    h.reload();
    assert_eq!(h.state(), "solved");

    let mut h = Host::with(json!({ "options": { "mode": "search" } }));
    h.click("Start");
    let (a, b) = ends(&h, 3);
    draw(&mut h, a, b);
    let before = h.app().grid.clone();
    h.reload();
    assert_eq!(h.app().grid, before);
}
