use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use ts_lang::keyboard::{Composer, ROWS, SPACE, from_code, from_latin};
use ts_lang::sandhi;
use ts_lang::syllable::{Syl, parse_zhuyin};

fn cfg() -> Config {
    Config { cases: 128, failure_persistence: None, rng_seed: RngSeed::Fixed(0x5453_5553_0003), ..Config::default() }
}

fn letters(want: usize) -> Vec<char> {
    let mut all: Vec<char> = ROWS.iter().flat_map(|row| row.iter().map(|k| k.zhuyin)).collect();
    all.push(SPACE.zhuyin);
    all.retain(|c| place(*c) == Some(want));
    all
}

fn initials() -> Vec<char> {
    letters(0)
}

fn medials() -> Vec<char> {
    letters(1)
}

fn finals() -> Vec<char> {
    letters(2)
}

fn symbol() -> impl Strategy<Value = char> {
    let mut all: Vec<char> = ROWS.iter().flat_map(|row| row.iter().map(|k| k.zhuyin)).collect();
    all.push(SPACE.zhuyin);
    proptest::sample::select(all)
}

fn place(c: char) -> Option<usize> {
    match c {
        'ㄅ'..='ㄙ' => Some(0),
        'ㄧ' | 'ㄨ' | 'ㄩ' => Some(1),
        'ㄚ'..='ㄦ' => Some(2),
        _ => None,
    }
}

proptest! {
    #![proptest_config(cfg())]

    #[test]
    fn composer_keeps_one_symbol_in_each_place(keys in prop::collection::vec(symbol(), 0..16)) {
        let mut composer = Composer::new();
        for c in keys {
            let before = composer.text();
            let out = composer.push(c);
            if let Some(done) = out {
                prop_assert!(parse_zhuyin(&done).is_some_and(|s| s.len() == 1), "{done}");
                prop_assert!(composer.is_empty());
                prop_assert!(composer.text().is_empty());
            } else if place(c).is_some() {
                let text = composer.text();
                let mut places = [false; 3];
                for ch in text.chars() {
                    let p = place(ch).unwrap();
                    prop_assert!(!places[p], "{text}");
                    places[p] = true;
                }
                let mut sorted: Vec<char> = text.chars().collect();
                sorted.sort_by_key(|ch| place(*ch));
                prop_assert_eq!(sorted.into_iter().collect::<String>(), text);
            } else if matches!(c, ' ' | 'ˉ' | '˙' | 'ˊ' | 'ˇ' | 'ˋ') {
                prop_assert_eq!(composer.text(), before);
            }
        }
    }

    #[test]
    fn typing_order_does_not_change_letters_of_different_places(
        initial in prop::sample::select(initials()),
        medial in prop::sample::select(medials()),
        final_ in prop::sample::select(finals()),
    ) {
        let mut left = Composer::new();
        let mut right = Composer::new();
        for ch in [initial, medial, final_] {
            left.push(ch);
        }
        for ch in [final_, medial, initial] {
            right.push(ch);
        }
        prop_assert_eq!(left.text(), right.text());
    }

    #[test]
    fn backspace_removes_the_last_letter_and_does_not_restore_a_replaced_one(keys in prop::collection::vec(symbol(), 1..8)) {
        let mut composer = Composer::new();
        let mut last = None;
        for c in &keys {
            if place(*c).is_some() {
                composer.push(*c);
                last = Some(*c);
            }
        }
        let Some(last) = last else { return Ok(()) };
        let before = composer.text();
        prop_assert!(composer.backspace());
        let after = composer.text();
        prop_assert!(!after.contains(last));
        for ch in before.chars() {
            if ch != last {
                prop_assert!(after.contains(ch));
            }
        }
    }

    #[test]
    fn latin_keys_and_codes_name_the_same_symbol(i in 0usize..ROWS.iter().map(|r| r.len()).sum::<usize>()) {
        let keys: Vec<_> = ROWS.iter().flat_map(|r| r.iter()).copied().collect();
        let key = keys[i];
        prop_assert_eq!(from_code(key.code), Some(key.zhuyin));
        prop_assert_eq!(from_latin(key.latin), Some(key.zhuyin));
        prop_assert_eq!(from_latin(key.latin.to_ascii_uppercase()), Some(key.zhuyin));
    }

    #[test]
    fn sandhi_keeps_citation_tones_and_speaks_a_real_tone(
        words in prop::collection::vec((0u8..6, 1u8..=5), 0..8),
    ) {
        let phrase: Vec<(String, Vec<Syl>)> = words
            .iter()
            .enumerate()
            .map(|(i, (base, tone))| {
                let base = ["ma", "yi", "bu", "hao", "ren"][usize::from(*base) % 5];
                let syl = Syl::new(base, *tone).unwrap_or_else(|| Syl::new("ma", 1).unwrap());
                (format!("w{i}"), vec![syl])
            })
            .collect();
        let spoken = sandhi::apply(&phrase);
        prop_assert_eq!(spoken.len(), phrase.len());
        for (got, (_, syls)) in spoken.iter().zip(&phrase) {
            prop_assert_eq!(got.citation, syls[0].tone);
            prop_assert!((1..=5).contains(&got.spoken));
        }
    }
}

#[test]
fn cheap_and_pretty_keep_a_neutral_second_syllable() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    for name in ["lexicon.json", "lexicon/vocab.json", "vocab.json"] {
        let text = std::fs::read_to_string(root.join(name)).unwrap();
        assert!(text.contains("ㄆㄧㄢˊ ˙ㄧ"), "{name}");
        assert!(text.contains("pián yi"), "{name}");
        assert!(text.contains("ㄆㄧㄠˋ ˙ㄌㄧㄤ"), "{name}");
        assert!(text.contains("piào liang"), "{name}");
        assert!(!text.contains("ㄆㄧㄢˊ ㄧˊ"), "{name}");
        assert!(!text.contains("ㄆㄧㄠˋ ㄌㄧㄤˋ"), "{name}");
    }
    let cheap = parse_zhuyin("ㄆㄧㄢˊ ˙ㄧ").unwrap();
    let pretty = parse_zhuyin("ㄆㄧㄠˋ ˙ㄌㄧㄤ").unwrap();
    assert_eq!(cheap[1].tone, 5);
    assert_eq!(pretty[1].tone, 5);
}

#[test]
fn bu_before_a_fourth_tone_is_spoken_as_a_second_tone() {
    let bu = Syl::new("bu", 4).unwrap();
    let shi = Syl::new("shi", 4).unwrap();
    let spoken = sandhi::apply(&[("不".into(), vec![bu]), ("是".into(), vec![shi])]);
    assert_eq!(spoken[0].spoken, 2);
    assert_eq!(spoken[1].spoken, 4);
}
