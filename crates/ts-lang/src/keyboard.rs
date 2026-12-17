//! The standard Taiwan zhuyin layout (大千) on a US keyboard, and a composer that collects
//! key presses into a syllable.

use crate::syllable::parse_zhuyin;

/// One key of the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// `KeyboardEvent.code`, such as "KeyQ", "Digit1" or "Semicolon".
    pub code: &'static str,
    /// The character on the US key, in lower case.
    pub latin: char,
    /// A zhuyin letter, a tone mark (ˊ ˇ ˋ ˙), or a space for the first tone.
    pub zhuyin: char,
}

const fn key(code: &'static str, latin: char, zhuyin: char) -> Key {
    Key { code, latin, zhuyin }
}

/// The four rows of the layout, top to bottom, each from left to right.
pub const ROWS: [&[Key]; 4] = [
    &[
        key("Digit1", '1', 'ㄅ'),
        key("Digit2", '2', 'ㄉ'),
        key("Digit3", '3', 'ˇ'),
        key("Digit4", '4', 'ˋ'),
        key("Digit5", '5', 'ㄓ'),
        key("Digit6", '6', 'ˊ'),
        key("Digit7", '7', '˙'),
        key("Digit8", '8', 'ㄚ'),
        key("Digit9", '9', 'ㄞ'),
        key("Digit0", '0', 'ㄢ'),
        key("Minus", '-', 'ㄦ'),
    ],
    &[
        key("KeyQ", 'q', 'ㄆ'),
        key("KeyW", 'w', 'ㄊ'),
        key("KeyE", 'e', 'ㄍ'),
        key("KeyR", 'r', 'ㄐ'),
        key("KeyT", 't', 'ㄔ'),
        key("KeyY", 'y', 'ㄗ'),
        key("KeyU", 'u', 'ㄧ'),
        key("KeyI", 'i', 'ㄛ'),
        key("KeyO", 'o', 'ㄟ'),
        key("KeyP", 'p', 'ㄣ'),
    ],
    &[
        key("KeyA", 'a', 'ㄇ'),
        key("KeyS", 's', 'ㄋ'),
        key("KeyD", 'd', 'ㄎ'),
        key("KeyF", 'f', 'ㄑ'),
        key("KeyG", 'g', 'ㄕ'),
        key("KeyH", 'h', 'ㄘ'),
        key("KeyJ", 'j', 'ㄨ'),
        key("KeyK", 'k', 'ㄜ'),
        key("KeyL", 'l', 'ㄠ'),
        key("Semicolon", ';', 'ㄤ'),
    ],
    &[
        key("KeyZ", 'z', 'ㄈ'),
        key("KeyX", 'x', 'ㄌ'),
        key("KeyC", 'c', 'ㄏ'),
        key("KeyV", 'v', 'ㄒ'),
        key("KeyB", 'b', 'ㄖ'),
        key("KeyN", 'n', 'ㄙ'),
        key("KeyM", 'm', 'ㄩ'),
        key("Comma", ',', 'ㄝ'),
        key("Period", '.', 'ㄡ'),
        key("Slash", '/', 'ㄥ'),
    ],
];

/// The space bar, which types the first tone. It is apart from [`ROWS`] so that the rows can
/// be drawn as they are.
pub const SPACE: Key = key("Space", ' ', ' ');

fn keys() -> impl Iterator<Item = &'static Key> {
    const BAR: &[Key] = &[SPACE];
    ROWS.into_iter().flatten().chain(BAR)
}

/// The zhuyin symbol for a `KeyboardEvent.code`. "Space" gives a space, the first tone.
pub fn from_code(code: &str) -> Option<char> {
    keys().find(|k| k.code == code).map(|k| k.zhuyin)
}

/// The zhuyin symbol for the character a US keyboard types with that key.
pub fn from_latin(c: char) -> Option<char> {
    let c = c.to_ascii_lowercase();
    keys().find(|k| k.latin == c).map(|k| k.zhuyin)
}

/// Collects zhuyin symbols into one syllable, as Taiwan input methods do.
///
/// Every symbol has a place: initial, medial (ㄧ ㄨ ㄩ) or final. A symbol replaces the one
/// already in its place, so the typing order does not matter. A tone finishes the syllable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Composer {
    /// Symbols in typing order, at most one for each place.
    typed: Vec<char>,
}

/// 0 for an initial, 1 for a medial, 2 for a final.
fn place(c: char) -> Option<usize> {
    match c {
        'ㄅ'..='ㄙ' => Some(0),
        'ㄧ' | 'ㄨ' | 'ㄩ' => Some(1),
        'ㄚ'..='ㄦ' => Some(2),
        _ => None,
    }
}

impl Composer {
    /// An empty composer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes a zhuyin letter or a tone (a space or ˉ is the first tone). A tone returns the
    /// finished syllable in dictionary form, "ㄇㄚˇ" or "˙ㄇㄚ", and empties the composer.
    /// When the letters are not a Mandarin syllable, the tone is ignored and the letters stay,
    /// so that they can be corrected. Any other character is ignored.
    pub fn push(&mut self, c: char) -> Option<String> {
        if let Some(p) = place(c) {
            self.typed.retain(|t| place(*t) != Some(p));
            self.typed.push(c);
            return None;
        }
        let letters = self.text();
        let reading = match c {
            ' ' | 'ˉ' => letters,
            '˙' => format!("˙{letters}"),
            'ˊ' | 'ˇ' | 'ˋ' => format!("{letters}{c}"),
            _ => return None,
        };
        // Letters that can only be read as two syllables, such as ㄧㄟ, are refused as well.
        if parse_zhuyin(&reading)?.len() != 1 {
            return None;
        }
        self.clear();
        Some(reading)
    }

    /// Removes the symbol typed last. Returns false when there was none.
    pub fn backspace(&mut self) -> bool {
        self.typed.pop().is_some()
    }

    /// The letters so far, in writing order.
    pub fn text(&self) -> String {
        let mut letters = self.typed.clone();
        letters.sort_by_key(|c| place(*c));
        letters.into_iter().collect()
    }

    /// True when nothing is typed.
    pub fn is_empty(&self) -> bool {
        self.typed.is_empty()
    }

    /// Drops what was typed.
    pub fn clear(&mut self) {
        self.typed.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_keys(c: &mut Composer, keys: &str) -> Vec<String> {
        keys.chars().filter_map(|k| c.push(from_latin(k).unwrap())).collect()
    }

    #[test]
    fn layout_has_every_symbol_once() {
        let mut all: Vec<char> = keys().map(|k| k.zhuyin).collect();
        assert_eq!(all.len(), 42);
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 42);
        for c in ('ㄅ'..='ㄩ').chain("ˊˇˋ˙ ".chars()) {
            assert!(all.contains(&c), "{c}");
        }
        assert_eq!(from_code("Semicolon"), Some('ㄤ'));
        assert_eq!(from_code("Space"), Some(' '));
        assert_eq!(from_code("KeyZ"), Some('ㄈ'));
        assert_eq!(from_code("Enter"), None);
        assert_eq!(from_latin('Q'), Some('ㄆ'));
        assert_eq!(from_latin('='), None);
    }

    #[test]
    fn types_words_as_on_a_taiwan_keyboard() {
        // 你好, 台灣, 桌子, 兒
        let mut c = Composer::new();
        assert_eq!(type_keys(&mut c, "su3cl3"), ["ㄋㄧˇ", "ㄏㄠˇ"]);
        assert_eq!(type_keys(&mut c, "w96j0 "), ["ㄊㄞˊ", "ㄨㄢ"]);
        assert_eq!(type_keys(&mut c, "5ji y7"), ["ㄓㄨㄛ", "˙ㄗ"]);
        assert_eq!(type_keys(&mut c, "-6"), ["ㄦˊ"]);
        assert!(c.is_empty());
    }

    #[test]
    fn symbols_go_to_their_place() {
        let mut c = Composer::new();
        for s in ['ㄠ', 'ㄧ', 'ㄒ'] {
            assert_eq!(c.push(s), None);
        }
        assert_eq!(c.text(), "ㄒㄧㄠ");
        c.push('ㄐ');
        assert_eq!(c.text(), "ㄐㄧㄠ");
        assert_eq!(c.push('ˋ'), Some("ㄐㄧㄠˋ".into()));
    }

    #[test]
    fn backspace_removes_the_last_typed() {
        let mut c = Composer::new();
        c.push('ㄢ');
        c.push('ㄕ');
        assert!(c.backspace());
        assert_eq!(c.text(), "ㄢ");
        assert!(c.backspace());
        assert!(!c.backspace());
        assert!(c.is_empty());
    }

    #[test]
    fn a_tone_needs_a_real_syllable() {
        let mut c = Composer::new();
        assert_eq!(c.push('ˇ'), None);
        assert!(c.is_empty());
        c.push('ㄍ');
        c.push('ㄧ');
        assert_eq!(c.push('ˇ'), None);
        assert_eq!(c.text(), "ㄍㄧ");
        c.push('ㄐ');
        assert_eq!(c.push('ˇ'), Some("ㄐㄧˇ".into()));
        c.push('ㄧ');
        c.push('ㄟ');
        assert_eq!(c.push(' '), None);
    }
}
