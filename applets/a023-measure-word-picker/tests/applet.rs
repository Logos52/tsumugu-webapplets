use a023_measure_word_picker::*;
use ts_kit::host::{TestHost, all, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn letters<M>(n: &Node<M>) -> String {
    match n {
        Node::Text(t) => t.to_string(),
        Node::El(e) => e.kids.iter().map(letters).collect(),
        Node::Empty => String::new(),
    }
}
fn accepted(h: &Host, i: usize) -> bool {
    let (item, noun) = h.app().now();
    noun.accept.contains(&item.options[i])
}
fn answer(h: &mut Host, right: bool) {
    let i = (0..4).find(|i| accepted(h, *i) == right).unwrap();
    h.click_id(&format!("opt-{i}"));
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        match n {
            1 | 4 => answer(h, false),
            2 => h.key("3"),
            _ => answer(h, true),
        }
        h.key("Enter");
    }
    while !h.has_id("missed") {
        h.click("Practice again");
        while h.state() != "done" {
            answer(h, false);
            h.key("Enter");
        }
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, true);
        h.click_id("next");
    }
}
fn only(noun: &str, seed: u64) -> Host {
    let all = Host::new();
    let pack = &all.app().pack;
    let mut h = Host::with(json!({ "seed": seed, "packs": { "classifiers": {
        "version": 1, "classifiers": pack.classifiers, "nouns": [all.app().noun(noun).unwrap()]
    } } }));
    h.click("Start");
    h
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn four_measure_words_stand_there_and_the_wrong_ones_are_never_in_use_for_the_thing() {
    let nouns: Vec<String> = Host::new().app().pack.nouns.iter().map(|n| n.w.clone()).collect();
    assert_eq!(nouns.len(), 131);
    for w in &nouns {
        for seed in 1..=6 {
            let h = only(w, seed);
            let (item, noun) = h.app().now();
            assert_eq!(item.options.iter().collect::<BTreeSet<_>>().len(), 4, "{w}: {:?}", item.options);
            assert_eq!((0..4).filter(|i| accepted(&h, *i)).count(), 1, "{w}: {:?}", item.options);
            assert!(item.options.contains(&noun.accept[0]));
            assert!(!(item.options.contains(&"枝".into()) && item.options.contains(&"支".into())), "{w}: 枝 and 支 are the same word");
        }
    }
}

#[test]
fn a_thing_that_is_also_a_measure_word_does_not_count_itself() {
    for (noun, itself) in [("杯子", "杯"), ("碗", "碗")] {
        let mut h = only(noun, 3);
        let i = h.app().now().0.options.iter().position(|o| o == itself).unwrap();
        h.click_id(&format!("opt-{i}"));
        assert_eq!((h.state(), h.last().correct), ("feedback", Some(false)));
        assert!(h.shows("itself takes 個"), "{}", h.text());
    }
}

#[test]
fn after_the_answer_the_reason_stands_there() {
    for w in ["書", "桌子", "魚", "椅子", "便利商店", "老師"] {
        let mut h = only(w, 5);
        let noun = h.app().now().1.clone();
        let en = |w: &str| h.app().pack.classifiers.iter().find(|c| c.w == w).unwrap().en.clone();
        let (main, shown) = (en(&noun.accept[0]), format!("一{}{w}", noun.accept[0]));
        assert!(!h.shows(&main) && !h.text().replace(char::is_whitespace, "").contains(&shown), "{}", h.text());
        answer(&mut h, false);
        let item = h.app().now().0.clone();
        let chosen = &item.options[item.chosen.unwrap()];
        assert!(h.shows("Not this one") && h.shows(&format!("{chosen} is for ")), "{}", h.text());
        assert!(h.shows(noun.exception.as_deref().unwrap_or(&main)), "{}", h.text());
        assert!(noun.taiwan.is_none_or(|t| h.shows(&t)));
        assert_eq!((h.last().note("chosen"), h.last().note("expected")), (Some(chosen.as_str()), Some(noun.accept[0].as_str())));
    }
}

#[test]
fn the_reading_of_the_gap_comes_only_with_the_answer() {
    for noun in ["路", "便利商店", "電腦"] {
        let mut h = only(noun, 2);
        let above = |h: &Host| {
            let tree = h.view();
            let phrase = all(&tree).into_iter().find(|(_, e)| e.class.starts_with("counted")).unwrap().1;
            phrase.kids.iter().map(letters).collect::<String>()
        };
        let main = zh::syl(&h.env(), &h.app().now().1.accept[0])[0].clone();
        let py = if above(&h).chars().any(|c| c.is_ascii_lowercase()) { main.pinyin() } else { main.zhuyin_parts().0.to_string() };
        assert!(!above(&h).contains(&py), "{py} is above the gap: {}", above(&h));
        answer(&mut h, true);
        assert!(above(&h).contains(&py), "{}", above(&h));
    }
}

#[test]
fn a_round_has_10_things_and_no_measure_word_more_than_twice() {
    let mut h = Host::new();
    let mut before: BTreeSet<String> = BTreeSet::new();
    h.click("Start");
    for _ in 0..3 {
        let main: Vec<String> = h.app().items.iter().map(|i| h.app().noun(&i.noun).unwrap().accept[0].clone()).collect();
        assert_eq!(main.len(), 10);
        assert!(main.iter().all(|c| main.iter().filter(|o| *o == c).count() <= 2), "{main:?}");
        let now: BTreeSet<String> = h.app().run.ids.iter().cloned().collect();
        assert!(now.is_disjoint(&before), "new things in each round");
        before.extend(now);
        while h.state() != "done" {
            answer(&mut h, true);
            h.key("Enter");
        }
        h.click("Practice again");
    }
}

#[test]
fn a_reload_keeps_the_question() {
    let mut h = Host::new();
    h.click("Start");
    let item = h.app().now().0.clone();
    h.reload();
    assert_eq!(h.app().now().0, &item);
    answer(&mut h, false);
    let text = h.text();
    h.reload();
    assert_eq!((h.state(), h.text()), ("feedback", text));
}
