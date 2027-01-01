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
        let all = if n == 1 { "你好".to_string() } else { model(h, 9) };
        h.type_into(FIELD, &all);
        h.click_id("check");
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
