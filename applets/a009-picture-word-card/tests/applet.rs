use a009_picture_word_card::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let (item, t) = h.app().now();
    let i = item.of.iter().position(|w| (*w == t.word.w) == right).unwrap();
    h.click_id(&format!("opt-{i}"));
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            let (item, t) = h.app().now();
            let key = item.of.iter().position(|w| *w == t.word.w).unwrap() + 1;
            h.key(&key.to_string());
        } else {
            answer(h, n % 4 != 2);
        }
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h, true);
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn both_ways_come_in_a_round_and_the_english_waits() {
    let mut h = Host::new();
    assert!(h.app().all.len() >= 40, "{}", h.app().all.len());
    h.click("Start");
    let mut seen = [false; 2];
    for _ in 0..h.app().run.ids.len() {
        let (item, t) = h.app().now();
        seen[usize::from(item.named)] = true;
        assert!(item.of.len() == 4);
        let why = format!("“{}”", t.word.en);
        assert!(!h.all_text().contains(&why));
        answer(&mut h, true);
        assert!(h.all_text().contains(&why));
        h.click_id("next");
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn a_cup_is_never_beside_a_cup_of_coffee() {
    let h = Host::new();
    for (w, not) in [("杯子", "咖啡"), ("咖啡", "杯子"), ("茶", "咖啡"), ("水", "杯子"), ("車子", "公車")] {
        let t = h.app().all.iter().find(|t| t.word.w == w).unwrap();
        for seed in 0..60 {
            let of = t.fresh(&mut Rng::new(seed)).of;
            assert!(of.len() == 4 && !of.iter().any(|x| x == not), "{w}: {of:?}");
        }
    }
}

fn pictures() -> Value {
    let words = [
        (1, "tea", "喝茶", "hē chá", "to drink tea", vec![]),
        (2, "read", "看書", "kàn shū", "to read a book", vec!["圖書館"]),
        (3, "ball", "打籃球", "dǎ lán qiú", "to play basketball", vec![]),
        (3, "tennis", "打網球", "dǎ wǎng qiú", "to play tennis", vec![]),
        (3, "swim", "游泳", "yóu yǒng", "to swim", vec![]),
        (6, "library", "圖書館", "tú shū guǎn", "library", vec![]),
    ];
    let lesson = |n: u8| {
        let own = words.iter().filter(|w| w.0 == n);
        let own: Vec<Value> =
            own.map(|(_, id, w, py, en, not)| json!({"id": id, "w": w, "py": py, "en": en, "set": "do", "not": not, "alt": format!("The {id} picture")})).collect();
        json!({"lesson": n, "title": format!("Lesson {n}"), "goal": "x", "words": [{"w": "週末", "py": "zhōu mò", "en": "weekend"}], "pictures": own})
    };
    json!({"version": 1, "book": 1, "near": [], "lessons": (1..=6).map(lesson).collect::<Vec<_>>()})
}

fn lesson(n: u8, with_pictures: bool) -> Host {
    let mut packs = json!({"book1": pictures()});
    for id in ["tea", "read", "ball", "tennis", "swim", "library"].iter().filter(|_| with_pictures) {
        packs[format!("painted/{id}")] = json!("data:image/webp;base64,AAAA");
    }
    Host::with(json!({"packs": packs, "options": {"lesson": n, "stay": true}}))
}

#[test]
fn a_lesson_asks_with_its_own_painted_pictures_first_and_then_for_their_words() {
    let mut h = lesson(3, true);
    assert_eq!(h.app().all.len(), 10);
    h.click("Start");
    let asked: Vec<(bool, String)> = (0..h.app().run.ids.len())
        .map(|_| {
            let (item, t) = h.app().now();
            let of = (item.named, t.word.w.clone());
            assert_eq!(item.of.len(), 4);
            h.check_screen();
            answer(&mut h, true);
            h.click_id("next");
            of
        })
        .collect();
    assert_eq!(asked.iter().map(|a| a.0).collect::<Vec<_>>(), [[false; 5], [true; 5]].concat());
    assert_ne!(asked[4].1, asked[5].1);
    assert_eq!(h.state(), "done");
}

#[test]
fn a_lesson_with_too_few_painted_pictures_keeps_the_drawn_ones() {
    for n in [1, 2] {
        let h = lesson(n, true);
        assert!(h.app().all.len() >= 40 && h.app().all.iter().all(|t| t.way.is_none()));
    }
}

#[test]
fn a_picture_never_stands_beside_one_that_could_be_the_same() {
    let h = lesson(6, true);
    for t in h.app().all.iter().filter(|t| ["看書", "圖書館"].contains(&t.word.w.as_str())) {
        for seed in 0..40 {
            let of = t.fresh(&mut Rng::new(seed)).of;
            assert!(of.len() == 4 && !(of.contains(&"看書".to_string()) && of.contains(&"圖書館".to_string())), "{of:?}");
        }
    }
}

#[test]
fn a_question_without_its_picture_can_be_left_out() {
    let mut h = lesson(3, false);
    h.click("Start");
    assert!(h.text().contains("This question has no picture."), "{}", h.text());
    h.check_screen();
    for _ in 0..h.app().run.ids.len() {
        h.click_id("next");
    }
    assert_eq!(h.state(), "done");
}
