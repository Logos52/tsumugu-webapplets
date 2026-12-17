//! Telling characters apart by script.

use crate::simplified_chars::SIMPLIFIED_ONLY;
use std::sync::OnceLock;

/// True for a Chinese character, 〇 included. Punctuation, kana and zhuyin are not.
pub fn is_han(c: char) -> bool {
    matches!(c,
        '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{323af}'
        | '〇')
}

/// The characters of `text` that belong to Simplified writing and never occur in ordinary
/// Traditional text, each once, in the order they appear. Characters that both scripts use,
/// such as 后, 里, 台, 干, 面, 只, 系 and 云, are not reported.
pub fn simplified_only(text: &str) -> Vec<char> {
    static SORTED: OnceLock<Vec<char>> = OnceLock::new();
    let list = SORTED.get_or_init(|| SIMPLIFIED_ONLY.chars().collect());
    let mut found = Vec::new();
    for c in text.chars() {
        if list.binary_search(&c).is_ok() && !found.contains(&c) {
            found.push(c);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_sorted_and_unique() {
        let v: Vec<char> = SIMPLIFIED_ONLY.chars().collect();
        assert!(v.windows(2).all(|w| w[0] < w[1]));
        assert!(v.iter().all(|c| is_han(*c) || "讠饣钅纟".contains(*c)));
        assert!(v.len() > 2500);
    }

    #[test]
    fn finds_simplified_characters() {
        assert_eq!(simplified_only("这里的体育馆，他们骑马去。讠"), ['这', '体', '馆', '们', '骑', '马', '讠']);
        assert_eq!(simplified_only("这这"), ['这']);
        for c in "国学见说听开关从亲对时间钱饭车门东".chars() {
            assert_eq!(simplified_only(&c.to_string()), [c]);
        }
    }

    #[test]
    fn leaves_traditional_text_alone() {
        for t in [
            "皇后、公里、台灣、干涉、面子、只有、系統、云云",
            "我們在圖書館後面吃麵，什麼都沒買。",
            "他起床以後去爬山，山峰上有一群人在晒太陽。",
            "老么煮了粽子，味道很淡，新庄的秘密很多。",
            "周先生游泳，占位子，合作，回家，借書，準備考卷，志願，布丁，范小姐。",
            "ㄋㄧˇ ㄏㄠˇ nǐ hǎo 123",
        ] {
            assert_eq!(simplified_only(t), [], "{t}");
        }
    }

    #[test]
    fn han_characters() {
        assert!("我〇龜㐷𠮷".chars().all(is_han));
        assert!(!"，a1ㄅあ。".chars().any(is_han));
    }
}
