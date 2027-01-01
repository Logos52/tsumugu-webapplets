use std::collections::BTreeSet;
use ts_grammar::Checker;
use ts_packs::{CheckerPack, Pack};

fn pack() -> CheckerPack {
    CheckerPack::read(include_str!("../../../packs/checker.json")).unwrap()
}

fn found(checker: &Checker, sentence: &str) -> Vec<String> {
    let chars: Vec<char> = sentence.chars().collect();
    let piece = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
    checker.check(sentence).into_iter().map(|m| format!("{} {}", m.rule, piece(m.start, m.end))).collect()
}

#[test]
fn right_sentences_get_no_hint() {
    let checker = Checker::new(&pack()).unwrap();
    let marked = include_str!("unmarked.txt").lines().filter(|s| !found(&checker, s).is_empty());
    assert_eq!(marked.collect::<Vec<_>>(), Vec::<&str>::new());
}

#[test]
fn mistakes_are_marked_in_their_place() {
    let checker = Checker::new(&pack()).unwrap();
    for line in include_str!("marked.txt").lines() {
        let mut parts = line.split('\t');
        let sentence = parts.next().unwrap();
        assert_eq!(found(&checker, sentence), parts.collect::<Vec<_>>(), "{sentence}");
    }
}

#[test]
fn every_rule_has_an_example() {
    let tried: BTreeSet<&str> =
        include_str!("marked.txt").lines().flat_map(|l| l.split('\t').skip(1)).filter_map(|m| m.split(' ').next()).collect();
    let rules = pack().rules;
    let ids: BTreeSet<&str> = rules.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids.len(), rules.len(), "two rules have the same id");
    assert_eq!(ids.difference(&tried).collect::<Vec<_>>(), Vec::<&&str>::new());
}

#[test]
fn a_reason_is_filled_in_and_short() {
    let checker = Checker::new(&pack()).unwrap();
    for sentence in include_str!("marked.txt").lines().filter_map(|l| l.split('\t').next()) {
        for m in checker.check(sentence) {
            assert!(!m.why.contains(['{', '}', '|']), "{sentence}: {}", m.why);
            assert!(m.why.chars().count() <= 110, "{sentence}: {}", m.why);
        }
    }
}

#[test]
fn any_text_can_be_checked() {
    let checker = Checker::new(&pack()).unwrap();
    for text in ["", " ", "。。。", "abc", "wǒ xǐhuān", "ㄨㄛˇ", "😀我", "我\n你\t他", "１２３", "的的的的的的的的的的", "𠀀𠀁是𠀂"]
    {
        for m in checker.check(text) {
            assert!(m.start < m.end && m.end <= text.chars().count());
        }
    }
    assert!(checker.check(&"我把書放在桌子上，然後".repeat(400)).len() < 2000);
}

#[test]
fn a_very_long_text_needs_little_memory() {
    let long = ["我喜歡他的書和他喜歡的電影".repeat(3000), "我昨天去了台灣, 很好玩".repeat(3000), "。".repeat(50_000)];
    let small = std::thread::Builder::new().stack_size(256 * 1024);
    let run = move || {
        let checker = Checker::new(&pack()).unwrap();
        long.iter().for_each(|t| drop(checker.check(t)));
    };
    small.spawn(run).unwrap().join().unwrap();
}

#[test]
fn full_stops_of_a_latin_keyboard_end_a_sentence_too() {
    let checker = Checker::new(&pack()).unwrap();
    assert_eq!(found(&checker, "你有沒有姐姐嗎? 他很好."), ["q-two 嗎"]);
    assert!(found(&checker, "這個3.5公斤, 那個4公斤.").is_empty());
}
