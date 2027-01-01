use a038_picture_description::*;
use ts_kit::host::{TestHost, all, shared_checks};
use ts_kit::packs::text;
use ts_kit::prelude::*;

type Host = TestHost<App>;

const FIELD: &str = "Write two or three sentences";

fn model(h: &Host, n: usize) -> String {
    h.app().now().1.p.model.iter().take(n).map(|l| text(&l.t)).collect()
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            h.type_into(FIELD, WRONG);
            h.click_id("check");
            h.wait(600.0);
            h.click_id("fine-1");
            h.type_into(FIELD, "桌子上有一個書。你好。");
            h.click("Check again");
            h.wait(600.0);
            h.click("Compare with the model");
        } else {
            let all = model(h, 9);
            h.type_into(FIELD, &all);
            h.click_id("check");
        }
        h.wait(300.0);
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        let all = model(h, 9);
        h.type_into(FIELD, &all);
        h.click_id("check");
        h.click_id("next");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_model_sentences_use_every_useful_word() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 7);
    for t in &h.app().all {
        let all: String = t.p.model.iter().map(|l| text(&l.t)).collect();
        assert_eq!(t.uses(&all).len(), t.useful.len(), "{}", t.p.id);
        assert!(t.useful.iter().all(|w| w.r.is_some()), "{}: a useful word is not in a model sentence", t.p.id);
    }
}

#[test]
fn a_word_gets_its_tick_while_you_type() {
    let mut h = Host::new();
    h.click("Start");
    let (_, scene) = h.app().now();
    let (w, first) = (scene.useful[0].w.clone(), scene.p.model[0].en.clone());
    let all = scene.useful.len();
    assert!(!h.all_text().contains("used"));
    h.type_into(FIELD, &w);
    assert!(h.all_text().contains("used"));
    assert!(!h.all_text().contains(&first), "the model waits");
    h.click_id("check");
    assert!(h.all_text().contains(&first));
    assert!(h.all_text().contains(&format!("You used 1 of the {all} words")));
}

fn room(h: &Host) -> Scene {
    h.app().all.iter().find(|t| t.p.id == "describe-room").unwrap().clone()
}

#[test]
fn words_for_counting_come_before_words_for_places() {
    let h = Host::new();
    let w: Vec<_> = room(&h).useful.iter().map(|t| t.w.clone()).collect();
    assert_eq!(w, ["張", "隻", "本", "扇", "在", "上面"]);
    let stall = h.app().all.iter().find(|t| t.p.id == "describe-night-market").unwrap();
    let w: Vec<_> = stall.useful.iter().map(|t| t.w.as_str()).collect();
    assert_eq!(w, ["個", "杯", "盤", "在", "後面", "右邊"]);
}

#[test]
fn a_word_you_used_is_green_in_every_model_sentence() {
    let h = Host::new();
    let room = room(&h);
    assert_eq!(room.said("有一隻貓。"), ["一", "有", "貓", "隻"].into());
    assert_eq!(room.said("you3 yi4 zhi1 mao1"), ["一", "有", "貓", "隻"].into());
    assert!(!room.said("房間很大。").contains("間"));
}

#[test]
fn each_sentence_stands_beside_the_closest_one_of_the_model() {
    let h = Host::new();
    let room = room(&h);
    let of = |s: &str| {
        let b = room.beside(s);
        (b.to.iter().map(Vec::len).collect::<Vec<_>>(), b.alone.len())
    };
    assert_eq!(of("房間裡有一隻貓。貓在椅子上面。桌子上面有一本書。"), (vec![0, 0, 2, 1, 0], 0));
    assert_eq!(of("你好。牆上有窗戶。"), (vec![0, 0, 0, 0, 1], 1));
    assert_eq!(of("yǒu yì zhī māo. zhuōzi shàngmiàn yǒu yì běn shū."), (vec![0, 0, 1, 1, 0], 0));
    assert_eq!(of("ㄧㄡˇ ㄧˋ ㄓ ㄇㄠ"), (vec![0, 0, 1, 0, 0], 0));
    assert_eq!(of("有在的一。"), (vec![0; 5], 1));
}

#[test]
fn the_same_sentence_is_written_once() {
    let mut h = Host::new();
    h.click("Start");
    let n = h.app().now().1.p.model.len();
    let first = model(&h, 1);
    h.type_into(FIELD, &format!("{first}你好。"));
    h.click_id("check");
    let all = h.all_text();
    assert!(all.contains("Both") && !all.contains("Model"), "{all}");
    assert!(all.contains("You could also write") && n > 1);
    h.click_id("next");
    let every = model(&h, 9);
    h.type_into(FIELD, &every);
    h.click_id("check");
    assert!(!h.all_text().contains("You could also write"));
}

#[test]
fn a_number_stays_with_its_measure_word_and_the_thing() {
    let mut h = Host::with(json!({"ruby": "zhuyin"}));
    let mut seen = BTreeSet::new();
    while seen.len() < h.app().all.len() {
        h.click_id(if h.state() == "done" { "again" } else { "go" });
        while h.state() != "done" {
            let every = model(&h, 9);
            h.type_into(FIELD, &every);
            h.click_id("check");
            together(&h);
            seen.insert(h.app().now().1.p.id.clone());
            h.click_id("next");
        }
    }
}

fn together(h: &Host) {
    let (_, scene) = h.app().now();
    let mut want = vec![];
    for l in &scene.p.model {
        let counted = l.t.windows(3).filter(|w| w[0].w == "一" && scene.useful.iter().any(|u| u.w == w[1].w) && !w[2].is_punct());
        want.extend(counted.map(|w| w.iter().map(|t| t.w.clone()).collect::<String>()));
    }
    let tree = h.view();
    let word = |g: &Node<_>| g.el().and_then(|g| g.kids[0].el()).and_then(|w| w.get("data-word").map(String::from)).unwrap_or_default();
    let together: Vec<String> =
        all(&tree).iter().filter(|(_, e)| e.class == "nb").map(|(_, e)| e.kids.iter().map(word).collect()).collect();
    assert!(!want.is_empty() && want.iter().all(|w| together.contains(w)), "{want:?} in {together:?}");
}

const WRONG: &str = "桌子上有一個書。貓在椅子下面。我喜歡這隻貓，它是很可愛。";

fn places(h: &Host) -> usize {
    let (item, _) = h.app().now();
    item.hints.open.len()
}

#[test]
fn a_mistake_is_shown_before_the_model_and_can_be_changed() {
    let mut h = Host::new();
    h.click("Start");
    let model = h.app().now().1.p.model[0].en.clone();
    h.type_into(FIELD, WRONG);
    h.click("Check");
    assert_eq!((h.state(), places(&h)), ("answering", 2), "{:?}", h.app().now().0.hints);
    let all = h.all_text();
    assert!(all.contains("2 places to check") && all.contains("一個書") && all.contains("Compare with the model"), "{all}");
    assert!(!all.contains(&model), "the model waits");
    h.type_into(FIELD, "桌子上有一本書。貓在椅子下面。我喜歡這隻貓，它是很可愛。");
    h.click("Check again");
    assert_eq!((h.state(), places(&h)), ("answering", 1));
    assert!(h.all_text().contains("1 place to check"));
    h.type_into(FIELD, "桌子上有一本書。貓在椅子下面。我喜歡這隻貓，牠很可愛。");
    h.click("Check again");
    assert_eq!(h.state(), "checked");
    let all = h.all_text();
    assert!(all.contains(&model) && all.contains("The grammar check found no mistake, but it doesn’t catch everything."));
}

#[test]
fn a_hint_can_be_waved_away_and_stays_away() {
    let mut h = Host::new();
    h.click("Start");
    h.type_into(FIELD, WRONG);
    h.click_id("check");
    h.wait(600.0);
    h.click_id("fine-0");
    assert_eq!(places(&h), 1);
    h.type_into(FIELD, &format!("{WRONG}今天天氣很好。"));
    h.click_id("check");
    assert_eq!((h.state(), places(&h)), ("answering", 1), "only the other one comes back");
    h.wait(600.0);
    h.click_id("fine-0");
    assert_eq!(places(&h), 0);
    h.wait(600.0);
    h.click("Compare with the model");
    assert_eq!(h.state(), "checked");
    assert!(!h.all_text().contains("Check this"));
}

#[test]
fn whoever_goes_on_sees_the_hint_beside_the_model() {
    let mut h = Host::new();
    h.click("Start");
    h.type_into(FIELD, WRONG);
    h.click_id("check");
    h.wait(600.0);
    h.click("Compare with the model");
    assert_eq!(h.state(), "checked");
    assert_eq!(h.all_text().matches("Check this").count(), 2);
}

#[test]
fn the_grammar_check_says_when_it_cannot_read_the_text() {
    let mut h = Host::new();
    h.click("Start");
    h.type_into(FIELD, "zhuōzi shàng yǒu yí ge shū");
    h.click_id("check");
    assert_eq!(h.state(), "checked");
    assert!(h.all_text().contains("The grammar check reads characters only."));
}

#[test]
fn no_model_sentence_gets_a_hint() {
    let mut h = Host::new();
    let scenes = h.app().all.clone();
    h.click("Start");
    for s in scenes {
        let all: String = s.p.model.iter().map(|l| text(&l.t)).collect();
        h.type_into(FIELD, &all);
        h.click_id("check");
        assert_eq!(h.state(), "checked", "{all}: {:?}", h.app().now().0.hints.open);
        h.click_id("next");
        if h.state() == "done" {
            h.click_id("again");
        }
        if h.state() == "idle" {
            h.click("Start");
        }
    }
}

#[test]
fn a_text_saved_before_the_hints_came_opens_again() {
    let item: Item = serde_json::from_str(r#"{"typed":{"text":"有貓","keys":false}}"#).unwrap();
    assert_eq!((item.typed.text.as_str(), item.hints), ("有貓", Default::default()));
}

#[test]
fn a_hint_stands_only_in_its_own_sentence() {
    let mut h = Host::new();
    h.click("Start");
    h.type_into(FIELD, "你有沒有姐姐嗎？他是老師嗎？");
    h.click_id("check");
    h.wait(600.0);
    h.click("Compare with the model");
    assert_eq!(h.all_text().matches("Check this").count(), 1);
}

#[test]
fn after_waving_a_hint_away_the_page_doesnt_say_that_it_found_nothing() {
    let mut h = Host::new();
    h.click("Start");
    h.type_into(FIELD, "桌子上有一個書。");
    h.click_id("check");
    h.wait(600.0);
    h.click_id("fine-0");
    h.wait(600.0);
    h.click_id("check");
    assert_eq!(h.state(), "checked");
    assert!(!h.all_text().contains("found no mistake"));
}

#[test]
fn a_second_press_takes_away_no_hint_that_nobody_has_read() {
    let mut h = Host::new();
    h.click("Start");
    h.type_into(FIELD, WRONG);
    h.click_id("check");
    h.wait(130.0);
    h.click_id("fine-0");
    h.click_id("check");
    assert_eq!((h.state(), places(&h)), ("answering", 2));
    h.wait(600.0);
    h.click_id("fine-0");
    h.click_id("fine-0");
    assert_eq!((h.state(), places(&h)), ("answering", 1), "the next hint has moved under the finger");
    h.wait(600.0);
    h.click_id("fine-0");
    h.click_id("check");
    assert_eq!((h.state(), places(&h)), ("answering", 0));
    h.wait(600.0);
    h.click_id("check");
    assert_eq!(h.state(), "checked");
}
