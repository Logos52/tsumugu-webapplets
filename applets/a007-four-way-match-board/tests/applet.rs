use a007_four_way_match_board::board::*;
use a007_four_way_match_board::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn stacks(h: &Host) -> Vec<Stack> {
    h.app().board.stacks.clone()
}
/// Two stacks that go together, and two that do not.
fn good(h: &Host) -> Option<(usize, usize)> {
    some_pair(h, true)
}
fn bad(h: &Host) -> Option<(usize, usize)> {
    some_pair(h, false)
}
fn some_pair(h: &Host, fits: bool) -> Option<(usize, usize)> {
    let (b, all) = (&h.app().board, stacks(h));
    let open: Vec<&Stack> = all.iter().filter(|s| !s.done()).collect();
    open.iter()
        .flat_map(|x| open.iter().map(move |y| (x, y)))
        .find(|(x, y)| x.id != y.id && !b.same_kind(x, y) && b.fits(x, y) == fits)
        .map(|(x, y)| (x.id, y.id))
}
fn press(h: &mut Host, id: usize) {
    h.click_id(&format!("tile-{id}"));
}
fn join(h: &mut Host, (a, b): (usize, usize)) {
    press(h, a);
    press(h, b);
}
fn clear(h: &mut Host) {
    while let Some(p) = good(h) {
        join(h, p);
    }
    h.wait(2000.0);
}

/// Goes from the focused tile to another one with the arrow keys alone.
fn walk(h: &mut Host, to: usize) {
    let keys = [("ArrowLeft", -1, 0), ("ArrowRight", 1, 0), ("ArrowUp", 0, -1), ("ArrowDown", 0, 1)];
    let from: usize = h.focused().and_then(|f| f.strip_prefix("tile-")).expect("a tile has the focus").parse().unwrap();
    let b = h.app().board.clone();
    let mut ways: Vec<(usize, Vec<&str>)> = vec![(from, vec![])];
    let mut i = 0;
    while ways[i].0 != to {
        let (at, way) = ways[i].clone();
        for (k, dx, dy) in keys {
            if let Some(n) = b.toward(b.get(at).unwrap().at, dx, dy).filter(|n| ways.iter().all(|w| w.0 != *n)) {
                ways.push((n, way.iter().copied().chain([k]).collect()));
            }
        }
        i += 1;
        assert!(i < ways.len(), "the arrow keys do not lead from tile {from} to tile {to}");
    }
    for k in ways[i].1.clone() {
        h.key(k);
        // A browser moves the focus with the next frame.
        h.wait(60.0);
    }
    assert_eq!(h.focused(), Some(format!("tile-{to}").as_str()));
}
/// Joins two tiles as a learner would, listening to every sound tile.
fn slowly(h: &mut Host, (a, b): (usize, usize)) {
    for id in [a, b] {
        let heard = h.app().board.get(id).unwrap().has(Kind::Sound);
        press(h, id);
        if heard {
            h.wait(900.0);
        }
    }
}

/// Presses, drags and keys; a tile put down again; two wrong pairs.
fn play(h: &mut Host) {
    h.click("Start");
    let (a, b) = good(h).unwrap();
    press(h, a);
    press(h, a);
    slowly(h, (a, b));
    let wrong = bad(h).unwrap();
    slowly(h, wrong);
    let (a, b) = good(h).unwrap();
    h.drag(&a.to_string(), &b.to_string(), 0);
    h.wait(900.0);
    // The whole way with the keyboard.
    let (a, b) = good(h).unwrap();
    walk(h, a);
    h.key("Enter");
    h.wait(900.0);
    walk(h, b);
    h.key(" ");
    h.wait(900.0);
    let wrong = bad(h).unwrap();
    slowly(h, wrong);
    while h.app().board.stacks.iter().filter(|s| s.done()).count() < 3 {
        let p = good(h).unwrap();
        slowly(h, p);
        h.wait(900.0);
    }
    // A complete word can still be heard.
    let done = stacks(h).into_iter().find(Stack::done).unwrap().id;
    press(h, done);
    h.wait(900.0);
    while let Some(p) = good(h) {
        slowly(h, p);
    }
    h.wait(2500.0);
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// Every word of the list is put on a board and shows its four tiles.
#[test]
fn each_word_appears_as_characters_reading_audio_and_meaning() {
    let mut h = Host::new();
    h.click("Start");
    let b = &h.app().board;
    assert_eq!((b.cards.len(), b.stacks.len()), (4, 16));
    for w in 0..4 {
        for k in KINDS {
            let n = b.stacks.iter().filter(|s| Tile::of(s.tiles[0]) == Tile { word: w, kind: k }).count();
            assert_eq!(n, 1, "{} has one tile for its {}", b.cards[w].w, k.name());
        }
    }
    let places: BTreeSet<usize> = b.stacks.iter().map(|s| s.at).collect();
    assert_eq!(places.len(), 16, "every tile has its own place");
    for s in stacks(&h) {
        let t = Tile::of(s.tiles[0]);
        let (c, name) = (h.app().board.cards[t.word].clone(), h.attr(&format!("tile-{}", s.id), "aria-label").unwrap());
        match t.kind {
            Kind::Characters => assert_eq!(name, c.w),
            Kind::Meaning => assert_eq!(name, c.en),
            Kind::Reading => assert_eq!(name, format!("reading {}", c.zy)),
            Kind::Sound => assert!(name.starts_with("sound") && !name.contains(&c.w) && !name.contains(&c.zy), "{name}"),
        }
    }
    // Every word of the list can be shown in all four ways.
    for w in &h.env().words {
        assert!(!w.w.is_empty() && !w.zy.is_empty() && !w.py.is_empty() && !w.en.is_empty(), "{}", w.w);
        assert_eq!(h.env().clip_word(w).syl.len(), w.syl.len());
    }
}

#[test]
fn the_reading_is_pinyin_when_the_learner_chose_pinyin() {
    let mut h = Host::with(json!({ "ruby": "pinyin" }));
    h.click("Start");
    let names = h.controls();
    for c in &h.app().board.cards {
        assert!(names.contains(&format!("reading {}", c.py)), "{} is not in {names:?}", c.py);
    }
}

#[test]
fn a_sound_tile_plays_when_it_is_touched() {
    let mut h = Host::new();
    h.click("Start");
    for s in stacks(&h) {
        let t = Tile::of(s.tiles[0]);
        let before = h.played.len();
        press(&mut h, s.id);
        assert_eq!(h.played.len() - before, usize::from(t.kind == Kind::Sound));
        if t.kind == Kind::Sound {
            assert_eq!(h.played.last().unwrap().clips[0].text, h.app().board.cards[t.word].w);
        }
        press(&mut h, s.id);
    }
}

fn bases(c: &Card) -> Vec<String> {
    c.syl().into_iter().map(|s| s.base).collect()
}

/// 60 first boards and then 25 boards in a row for one learner.
#[test]
fn near_homophones_of_the_list_are_on_the_same_board() {
    let alike = |h: &Host| {
        let c = &h.app().board.cards;
        (0..4).any(|i| (0..i).any(|j| bases(&c[i]) == bases(&c[j])))
    };
    let mut seen = BTreeSet::new();
    for seed in 0..60 {
        let mut h = Host::with(json!({ "seed": seed }));
        h.click("Start");
        assert!(alike(&h), "{:?}", h.app().board.cards);
        seen.extend(h.app().board.cards.iter().map(|c| c.w.clone()));
    }
    assert!(seen.len() > 40, "the boards are not always the same: {seen:?}");
    let mut h = Host::new();
    for _ in 0..25 {
        h.key("Enter");
        assert!(alike(&h));
        clear(&mut h);
        assert_eq!(h.state(), "done");
    }
}

fn list(words: &[(&str, &str, &str)]) -> Value {
    let items: Vec<Value> = words.iter().map(|(w, zy, en)| json!({ "id": w, "hanzi": w, "zhuyin": zy, "gloss": en })).collect();
    json!({ "vocab": { "version": 1, "source": "student", "items": items } })
}

#[test]
fn three_words_with_one_sound_come_together_and_sound_alone_does_not_tell() {
    let mut h = Host::with(list(&[
        ("貓", "ㄇㄠ", "cat"),
        ("是", "ㄕˋ", "to be"),
        ("書", "ㄕㄨ", "book"),
        ("事", "ㄕˋ", "matter"),
        ("車", "ㄔㄜ", "vehicle"),
        ("試", "ㄕˋ", "to try"),
    ]));
    h.click("Start");
    let words: BTreeSet<String> = h.app().board.cards.iter().map(|c| c.w.clone()).collect();
    assert!(["是", "事", "試"].iter().all(|w| words.contains(*w)), "{words:?}");
    let of = |h: &Host, w: &str, k: Kind| {
        let b = &h.app().board;
        b.stacks.iter().find(|s| s.tiles.iter().any(|t| Tile::of(*t).kind == k && b.cards[Tile::of(*t).word].w == w)).unwrap().id
    };
    // The reading made for 事 looks like the one made for 是, so it fits 是 as well.
    let p = (of(&h, "是", Kind::Characters), of(&h, "事", Kind::Reading));
    join(&mut h, p);
    assert_eq!(h.state(), "pair-right");
    let p = (of(&h, "是", Kind::Meaning), of(&h, "是", Kind::Reading));
    join(&mut h, p);
    assert_eq!(h.state(), "pair-right");
    // Now both parts of 是 have a reading. They join, and one reading is free again.
    let p = (of(&h, "是", Kind::Characters), of(&h, "是", Kind::Meaning));
    join(&mut h, p);
    assert_eq!(h.state(), "pair-right");
    assert_eq!(stacks(&h).iter().filter(|s| s.tiles.len() == 3).count(), 1);
    // But the characters of one and the meaning of the other are not a pair.
    let p = (of(&h, "事", Kind::Characters), of(&h, "試", Kind::Meaning));
    join(&mut h, p);
    assert_eq!(h.state(), "pair-wrong");
    assert_eq!(h.last().error_type, Some(ErrorType::Meaning));
    assert!(h.shows("事 goes with “matter”."), "{}", h.text());
    clear(&mut h);
    assert_eq!(h.state(), "done");
    assert_eq!(h.completes()[0]["misses"], 1);
}

/// Pairs in any order never lead to a board that cannot be cleared.
#[test]
fn every_board_can_be_cleared_whatever_the_order() {
    let h = Host::new();
    let env = h.env();
    for (n, set) in sound_alikes(&env).into_iter().enumerate() {
        for seed in 0..20 {
            let mut rng = Rng::new(seed + 1000 * n as u64);
            let mut cards: Vec<Card> = set.iter().take(4).map(|w| Card::new(w)).collect();
            for w in &env.words {
                if cards.len() < 4 && set.iter().all(|o| together(&env, o, w)) && cards.iter().all(|c| !pick::same_meaning(&c.en, &w.en)) {
                    cards.push(Card::new(w));
                }
            }
            let mut b = Board::new(cards, &mut rng);
            let mut joins = 0;
            while !b.cleared() {
                let mut all: Vec<(usize, usize)> = Vec::new();
                for x in &b.stacks {
                    for y in &b.stacks {
                        if x.id != y.id && !b.same_kind(x, y) && b.fits(x, y) {
                            all.push((x.id, y.id));
                        }
                    }
                }
                let (x, y) = *rng.pick(&all).unwrap_or_else(|| panic!("no pair left on {b:?}"));
                b.join(x, y);
                assert!(b.is_whole(), "{b:?}");
                joins += 1;
                assert!(joins < 60);
            }
            assert_eq!(b.stacks.len(), 4);
        }
    }
}

#[test]
fn a_wrong_pair_clears_both_selections_and_logs_a_miss() {
    let mut h = Host::new();
    h.click("Start");
    let (a, b) = bad(&h).unwrap();
    press(&mut h, a);
    assert_eq!(h.state(), "one-selected");
    assert_eq!(h.attr(&format!("tile-{a}"), "aria-pressed").as_deref(), Some("true"));
    press(&mut h, b);
    assert_eq!(h.state(), "pair-wrong");
    assert_eq!(h.app().held, None);
    for id in [a, b] {
        assert_eq!(h.attr(&format!("tile-{id}"), "aria-pressed").as_deref(), Some("false"));
    }
    assert_eq!((h.results().len(), h.last().correct), (1, Some(false)));
    assert!(h.last().error_type.is_some());
    assert_eq!(h.app().misses, 1);
    assert!(h.shows("Not the same word") && h.shows("goes with"), "the learner sees what goes with the first tile");
    assert_eq!(stacks(&h).len(), 16, "nothing was joined");
    // The next press starts a new pair.
    press(&mut h, b);
    assert_eq!(h.state(), "one-selected");
    press(&mut h, b);
    assert_eq!(h.state(), "board");
}

#[test]
fn a_cleared_board_emits_complete_with_the_miss_count() {
    for misses in [0, 3] {
        let mut h = Host::new();
        h.click("Start");
        for _ in 0..misses {
            let p = bad(&h).unwrap();
            join(&mut h, p);
        }
        assert!(h.completes().is_empty());
        clear(&mut h);
        assert_eq!(h.state(), "done");
        assert_eq!(h.completes().len(), 1);
        assert_eq!(h.completes()[0]["misses"], misses);
        assert_eq!(h.results().iter().filter(|r| r.correct == Some(false)).count(), misses);
        assert_eq!(h.results().len(), misses + h.app().joins);
        for c in &h.app().board.cards {
            assert!(h.shows(&c.w) && h.shows(&c.en));
        }
    }
}

#[test]
fn another_tile_of_the_same_kind_changes_the_choice() {
    let mut h = Host::new();
    h.click("Start");
    let two: Vec<usize> = stacks(&h).iter().filter(|s| s.has(Kind::Meaning)).map(|s| s.id).take(2).collect();
    press(&mut h, two[0]);
    press(&mut h, two[1]);
    assert_eq!((h.state(), h.app().held), ("one-selected", Some(two[1])));
    assert!(h.results().is_empty());
}

/// From the first tile to the last screen without a mouse.
#[test]
fn the_board_can_be_cleared_with_the_keyboard_alone() {
    let mut h = Host::new();
    h.key("Enter");
    while let Some((a, b)) = good(&h) {
        walk(&mut h, a);
        h.key("Enter");
        walk(&mut h, b);
        h.key(" ");
        assert_eq!(h.state(), "pair-right");
    }
    h.wait(2000.0);
    assert_eq!(h.state(), "done");
}

#[test]
fn a_reload_keeps_the_board_even_after_the_last_pair() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..4 {
        let p = good(&h).unwrap();
        join(&mut h, p);
    }
    let before = h.app().board.clone();
    h.reload();
    assert_eq!(h.app().board, before);
    assert_eq!(h.state(), "board");
    while let Some(p) = good(&h) {
        join(&mut h, p);
    }
    assert_eq!((h.state(), h.completes().len()), ("pair-right", 0));
    h.reload();
    assert_eq!((h.state(), h.completes().len()), ("done", 1));
}

#[test]
fn a_list_of_one_word_is_filled_from_the_dictionary() {
    let mut h = Host::with(list(&[("買", "ㄇㄞˇ", "to buy")]));
    h.click("Start");
    assert_eq!(h.app().board.cards.len(), 4);
    clear(&mut h);
    assert_eq!(h.state(), "done");
}
