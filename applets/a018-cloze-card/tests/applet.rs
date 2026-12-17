use a018_cloze_card::items::{also_right, could_fit, options, possible};
use a018_cloze_card::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::{Sentence, SentencePack};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn pack(h: &Host) -> Vec<Sentence> {
    h.env().pack::<SentencePack>("sentences").unwrap().sentences
}
fn right(h: &Host) -> usize {
    let a = h.app().answer();
    h.app().item.options.iter().position(|o| *o == a).expect("the right word is an option")
}
fn rounds(h: &Host) -> usize {
    h.app().run.ids.len()
}
/// What stands in the blank, as a learner reads it.
fn in_blank(h: &Host) -> String {
    ts_kit::packs::strip(&h.text_in("blank")).chars().filter(|c| !c.is_ascii()).collect()
}

/// Picks every answer: with the keys, with the mouse, by dragging, and some wrong ones.
fn play(h: &mut Host) {
    h.click("Type it");
    h.click("One character");
    h.click("A whole word");
    h.click("Pick from four");
    h.click("Start");
    for n in 0..rounds(h) {
        let a = right(h);
        match n % 4 {
            0 => h.key(&(a + 1).to_string()),
            1 => h.click_id(&format!("opt-{}", (a + 1) % 4)),
            2 => h.drag(&format!("w{a}"), "blank", 0),
            _ => h.click_id(&format!("opt-{a}")),
        }
        assert_eq!(h.state(), "answered");
        h.wait(400.0);
        assert_eq!(h.state(), "feedback");
        if n == 1 {
            h.click("Play the sentence");
            h.settle(9000.0);
            h.click("Next");
            continue;
        }
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// Types answers: characters, pinyin, zhuyin on the screen keyboard, a hint, a wrong word.
fn play_typing(h: &mut Host) {
    h.click("Type it");
    h.click("Start");
    for n in 0..rounds(h) {
        let a = h.app().answer();
        let syl = zh::syl(&h.env(), &a);
        match n {
            1 => {
                let py: Vec<String> = syl.iter().map(|s| s.pinyin_number()).collect();
                h.type_into("Missing word", &py.join(" "));
                h.wait(100.0);
                h.click(&a);
                h.wait(100.0);
            }
            2 => {
                h.click("Show zhuyin keys");
                h.wait(100.0);
                let zy: Vec<String> = syl.iter().map(Syl::zhuyin).collect();
                h.type_into("Missing word", &zy.join(" "));
                h.wait(100.0);
                h.click(&a);
                h.click("Hide zhuyin keys");
                h.wait(100.0);
            }
            3 => {
                h.click("Show the sound");
                h.wait(100.0);
                h.type_into("Missing word", &a);
            }
            4 => h.type_into("Missing word", "水"),
            _ => h.type_into("Missing word", &a),
        }
        h.wait(100.0);
        if n % 2 == 0 {
            h.click("Check");
        } else {
            h.focus("answer");
            h.key("Enter");
        }
        h.wait(400.0);
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
}

#[test]
fn a_round_of_typing() {
    let mut h = Host::new();
    play_typing(&mut h);
    let marks = &h.app().run.marks;
    assert_eq!(marks[3], Mark::Half, "the sound was shown");
    assert_eq!(marks[4], Mark::Wrong);
    assert_eq!(h.app().run.count(Mark::Right), marks.len() - 2);
    assert_eq!(h.results()[3].hints_used, Some(1));
    h.keep("play-typing");
}

/// The keys on the screen are not in the recorded round, because a narrow screen has other
/// keys than a wide one.
#[test]
fn zhuyin_keys_on_the_screen_lead_to_characters() {
    let mut h = Host::new();
    h.click("Type it");
    h.click("Start");
    h.click("Show zhuyin keys");
    for _ in 0..rounds(&h) {
        let a = h.app().answer();
        for s in zh::syl(&h.env(), &a) {
            let (letters, tone) = s.zhuyin_parts();
            for c in letters.chars().chain([tone.unwrap_or(' ')]) {
                let id = if c == ' ' { "key-first".to_string() } else { format!("key-{:x}", c as u32) };
                if !h.has_id(&id) {
                    h.click_id("key-page");
                }
                h.click_id(&id);
            }
        }
        h.click(&a);
        h.click("Check");
        h.wait(400.0);
        assert_eq!(h.last().correct, Some(true), "{a}");
        h.key("Enter");
    }
}

#[test]
fn a_round_of_single_characters() {
    let mut h = Host::new();
    h.click("One character");
    h.click("Start");
    for n in 0..rounds(&h) {
        let a = right(&h);
        h.click_id(&format!("opt-{}", if n == 2 { (a + 1) % 4 } else { a }));
        h.wait(400.0);
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
    h.keep("play-character");
}

/// Every blank of the pack covers exactly one of the sentence's words. Only the other
/// setting leaves out a single character, and then the rest of the word stays.
#[test]
fn the_blank_covers_a_whole_word_unless_one_character_is_chosen() {
    let h = Host::new();
    let (env, all) = (h.env(), pack(&h));
    let words = possible(&env, &all, Cover::Word);
    assert_eq!(words.len(), all.iter().map(|s| s.blank.len()).sum::<usize>(), "every blank of the pack is used");
    for i in &words {
        let s = all.iter().find(|s| s.id == i.sentence).unwrap();
        assert!(i.gap.is_none() && !s.t[i.at].is_punct());
        assert_eq!(i.part(&s.t[i.at].w), s.t[i.at].w);
    }
    let one = possible(&env, &all, Cover::Character);
    assert!(one.len() > 150);
    for i in &one {
        let w = &all.iter().find(|s| s.id == i.sentence).unwrap().t[i.at].w;
        assert!(w.chars().count() > 1 && i.part(w).chars().count() == 1);
    }

    for (cover, n) in [("A whole word", None), ("One character", Some(1))] {
        let mut h = Host::new();
        h.click(cover);
        h.click("Start");
        for _ in 0..rounds(&h) {
            let (s, t) = h.app().here().unwrap();
            let (w, len) = (t.w.clone(), t.w.chars().count());
            let missing = n.unwrap_or(len);
            let said = if missing == 1 { "blank, 1 character".into() } else { format!("blank, {missing} characters") };
            assert!(h.text_in("blank").contains(&said), "{}", h.text_in("blank"));
            assert_eq!(in_blank(&h).chars().count(), len - missing);
            // The other words of the sentence are there, the missing one is not.
            let around: usize = s.t.iter().filter(|t| t.w == w).count() - 1;
            let shown = s.t.iter().filter(|t| !t.is_punct()).count() - 1;
            assert_eq!(h.controls().iter().filter(|c| c.split(',').next() == Some(&w)).count(), around + usize::from(n.is_none()));
            assert!(h.controls().len() >= shown);
            h.click_id("opt-0");
            h.wait(400.0);
            assert!(in_blank(&h).contains(&w), "the whole word stands there after the answer");
            h.key("Enter");
        }
    }
}

#[test]
fn only_sentences_of_the_sentence_pack_appear() {
    for cover in ["A whole word", "One character"] {
        let mut h = Host::new();
        let all = pack(&h);
        h.click(cover);
        for _ in 0..4 {
            h.key("Enter");
            for _ in 0..rounds(&h) {
                let i = h.app().item.clone();
                let s = all.iter().find(|s| s.id == i.sentence).expect("the sentence is in the pack");
                assert!(s.blank.contains(&i.at));
                assert!(h.shows(&s.en), "{}", h.text());
                h.click_id(&format!("opt-{}", right(&h)));
                h.wait(400.0);
                // With the answer in place, the screen shows the sentence of the pack.
                let seen: String = ts_kit::packs::strip(&h.text()).chars().filter(|c| ts_kit::lang::script::is_han(*c)).collect();
                assert!(seen.starts_with(&ts_kit::packs::bare(&s.t)), "{seen}");
                h.key("Enter");
            }
        }
    }
}

/// For every blank of the pack: the Traditional word is right, and its sound in zhuyin or
/// pinyin is not taken as an answer before characters are chosen.
#[test]
fn the_check_compares_traditional_characters() {
    let mut h = Host::new();
    h.click("Type it");
    h.click("Start");
    let a = h.app().answer();
    let syl = zh::syl(&h.env(), &a);
    for reading in [syl.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" "), syl.iter().map(Syl::pinyin).collect::<Vec<_>>().join(" ")] {
        h.type_into("Missing word", &reading);
        assert!(!h.app().can_check(), "{reading} is not written in characters");
        assert!(h.app().found.contains(&a), "{reading} leads to {a}: {:?}", h.app().found);
    }
    h.type_into("Missing word", &format!(" {a}。"));
    h.click("Check");
    h.wait(400.0);
    assert_eq!(h.last().correct, Some(true), "spaces and punctuation do not matter");

    // Simplified characters, and other characters with the same sound.
    for (id, typed, why) in [("s098-5", "学", "Simplified"), ("s053-2", "再", "The sound is right"), ("s015-5", "的", "different")] {
        let mut h = Host::new();
        h.click("Type it");
        h.click("Start");
        let mut saved = h.app().save();
        saved["run"]["ids"][0] = json!(id);
        saved["item"] = json!(Item::read(id).unwrap());
        h.store().set_own(&saved.to_string());
        h.reload();
        // The learner's own Simplified characters may stand on the screen.
        h.strict = false;
        h.type_into("Missing word", typed);
        h.click("Check");
        h.wait(400.0);
        let r = h.last();
        assert_eq!((r.correct, r.error_type), (Some(false), Some(ErrorType::Form)), "{typed} in {id}");
        if why != "different" {
            assert!(h.shows(why), "{}", h.text());
        }
    }
}

/// Every reading that can be typed for a blank leads to its characters.
#[test]
fn every_missing_word_can_be_typed_with_its_sound() {
    let h = Host::new();
    let (env, all) = (h.env(), pack(&h));
    for cover in [Cover::Word, Cover::Character] {
        for i in possible(&env, &all, cover) {
            let t = &all.iter().find(|s| s.id == i.sentence).unwrap().t[i.at];
            let syl = env.lex.syllables(t);
            let syl: Vec<Syl> = i.gap.map_or(syl.clone(), |g| vec![syl[g].clone()]);
            let zy = syl.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" ");
            let found = items::suggest(&env, &zy);
            assert!(found.contains(&i.part(&t.w)), "{zy} for {}: {found:?}", i.part(&t.w));
        }
    }
}

/// For every blank of the pack: four different options, one right, and no other that the pack
/// or the measure words of the noun would also accept.
#[test]
fn four_options_and_only_one_fits() {
    let h = Host::new();
    let (env, all) = (h.env(), pack(&h));
    for cover in [Cover::Word, Cover::Character] {
        for i in possible(&env, &all, cover) {
            let s = all.iter().find(|s| s.id == i.sentence).unwrap();
            for seed in 0..4 {
                let of = options(&mut Rng::new(seed), &env, s, i.at, i.gap);
                let a = i.part(&s.t[i.at].w);
                assert_eq!(of.len(), 4, "{}: {of:?}", i.id());
                assert_eq!(of.iter().collect::<std::collections::BTreeSet<_>>().len(), 4);
                assert_eq!(of.iter().filter(|o| **o == a).count(), 1);
                assert!(of.iter().filter(|o| **o != a).all(|o| !could_fit(&env, s, i.at, i.gap, o)), "{}: {of:?}", i.id());
            }
        }
    }
}

#[test]
fn a_typed_word_that_fits_as_well_is_right() {
    let h = Host::new();
    let (env, all) = (h.env(), pack(&h));
    let s = |id: &str| all.iter().find(|s| s.id == id).unwrap();
    assert_eq!(also_right(&env, s("s108"), 1), ["家"]);
    assert!(also_right(&env, s("s059"), 2).is_empty(), "快 already stands before the blank");
    assert!(also_right(&env, s("s097"), 9).is_empty(), "one sock is not a pair");
    assert!(could_fit(&env, s("s051"), 3, None, "好"));
    assert!(!could_fit(&env, s("s053"), 2, None, "再"));
}

#[test]
fn the_answer_is_not_on_the_screen_before_it_is_typed() {
    let mut h = Host::new();
    h.click("Type it");
    h.click("Start");
    for _ in 0..rounds(&h) {
        let (s, t) = h.app().here().unwrap();
        if s.t.iter().filter(|x| x.w.contains(&t.w)).count() == 1 {
            assert!(!h.text().contains(&t.w), "{} in {}", t.w, h.text());
        }
        let a = h.app().answer();
        h.type_into("Missing word", &a);
        h.click("Check");
        h.wait(400.0);
        assert!(h.text().contains(&a));
        h.key("Enter");
    }
}

#[test]
fn one_result_for_each_sentence() {
    let mut h = Host::new();
    h.click("Start");
    let w = right(&h);
    h.click_id(&format!("opt-{}", (w + 1) % 4));
    h.wait(400.0);
    h.wait(2000.0);
    assert_eq!(h.results().len(), 1);
    let d = h.last().detail.clone().unwrap();
    assert_eq!(d["word"], h.app().answer().as_str());
    assert_eq!(d["skill"], "recognise");
    assert_eq!(d["sentence"], h.app().item.sentence.as_str());
    assert!(d.contains_key("chosen"));
}

/// Words that went wrong come up again in the next round.
#[test]
fn a_missed_word_comes_back() {
    let mut h = Host::new();
    h.click("Start");
    let mut missed = vec![];
    for n in 0..rounds(&h) {
        let a = right(&h);
        if n < 2 {
            missed.push(h.app().answer());
        }
        h.click_id(&format!("opt-{}", if n < 2 { (a + 1) % 4 } else { a }));
        h.wait(400.0);
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
    h.key("Enter");
    let all = pack(&h);
    let next: Vec<String> = h
        .app()
        .run
        .ids
        .iter()
        .filter_map(|id| Item::read(id))
        .map(|i| all.iter().find(|s| s.id == i.sentence).unwrap().t[i.at].w.clone())
        .collect();
    assert!(missed.iter().all(|w| next.contains(w)), "{missed:?} in {next:?}");
}

#[test]
fn a_reload_keeps_the_sentence_and_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    let before = h.app().item.clone();
    h.reload();
    assert_eq!((h.app().item.clone(), h.state()), (before, "prompt"));
    h.click_id("opt-2");
    h.reload();
    assert_eq!(h.state(), "answered");
    h.wait(400.0);
    assert_eq!(h.state(), "feedback", "the answer is judged after the reload");
    assert_eq!(h.results().len(), 1);
    h.reload();
    h.wait(1000.0);
    assert_eq!((h.state(), h.results().len()), ("feedback", 1));

    let mut h = Host::new();
    h.click("Type it");
    h.click("Start");
    h.type_into("Missing word", "水ㄕ");
    h.reload();
    assert_eq!(h.app().typed.text, "水ㄕ");
}
