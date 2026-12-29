use a029_dictogloss::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::text;
use ts_kit::prelude::*;

type Host = TestHost<App>;
const FIELD: &str = "Tell the story in your own words";
const NOTES: &str = "Your notes, in any language";

fn story(h: &Host, lines: usize) -> String {
    h.app().now().1.p.lines.iter().take(lines).map(|l| text(&l.t)).collect()
}
fn write(h: &mut Host, lines: usize) {
    h.click_id("write");
    let t = story(h, lines);
    h.type_into(FIELD, &t);
    h.click("Check");
}
fn play(h: &mut Host) {
    h.click("Start");
    h.type_into(NOTES, "late, no breakfast");
    h.click_id("part-1");
    h.click_id("write");
    h.click_id("listen");
    write(h, 1);
    h.click_id("hear-1");
    h.click_id("next");
    write(h, 9);
    h.click_id("next");
    if h.has_id("missed") {
        h.click_id("missed");
        while h.state() != "done" {
            write(h, 9);
            h.click_id("next");
        }
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_whole_story_is_found_in_characters_and_in_pinyin() {
    let h = Host::new();
    for t in &h.app().all {
        let whole: String = t.p.lines.iter().map(|l| text(&l.t)).collect();
        assert_eq!(t.found(&whole).len(), t.words(), "{}", t.p.id);
        let lex = &h.env().lex;
        let syl: Vec<String> =
            t.p.lines.iter().flat_map(|l| &l.t).filter(|t| !t.is_punct()).flat_map(|t| lex.syllables(t)).map(|s| s.pinyin()).collect();
        let n = t.found(&syl.join(" ")).len();
        assert!(n * 10 >= t.words() * 9, "{}: {n} of {}", t.p.id, t.words());
    }
}

#[test]
fn words_count_once_and_in_any_order() {
    let h = Host::new();
    let t = h.app().task("p05");
    let n = |s: &str| t.found(s).len();
    assert_eq!(n("媽媽"), 1);
    assert_eq!(n("媽媽媽媽媽媽"), 1);
    assert_eq!(n("爸爸，媽媽"), 2);
    assert_eq!(n(""), 0);
    assert_eq!(n("hello"), 0);
}

#[test]
fn half_of_the_words_is_enough() {
    let h = Host::new();
    let t = h.app().task("p01");
    let judge = |s: String| {
        let mut item = Item { writing: true, ..Item::default() };
        item.typed.update(TypedMsg::Text(s));
        t.judge(&mut item).right
    };
    assert!(judge(t.p.lines[..3].iter().map(|l| text(&l.t)).collect()));
    assert!(!judge(text(&t.p.lines[0].t)));
}

#[test]
fn a_word_counts_only_when_it_was_written() {
    let h = Host::new();
    let has = |id: &str, typed: &str, w: &str| {
        let t = h.app().task(id);
        t.found(typed).into_iter().any(|(l, k)| t.p.lines[l].t[k].w == w)
    };
    assert!(!has("p02", "我昨天很晚回家", "碗"));
    assert!(has("p02", "我們吃了一碗麵", "碗"));
    assert!(has("p02", "yì wǎn miàn", "碗"));
    assert!(!has("p10", "房間很小", "間"));
    assert!(has("p10", "那間店", "間"));
    assert!(!has("p04", "今天早上", "上"));
    assert!(has("p04", "在沙發上", "上"));
}
