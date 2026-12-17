//! What has to be pressed for a word, and where each key is.

use crate::Msg;
use ts_kit::lang::keyboard::{ROWS, SPACE, from_code, from_latin};
use ts_kit::lang::script::is_han;
use ts_kit::prelude::*;
use ts_kit::typed::{self, Keys};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Zhuyin,
    Pinyin,
}

/// A piece of a word with the keys that type it: usually one character and one syllable.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub w: String,
    pub keys: Vec<char>,
}

impl Layout {
    /// The keys for one syllable. The tone comes last, as on a real keyboard. In zhuyin the
    /// first tone is a space; in pinyin tones are the numbers 1 to 5.
    pub fn keys(self, s: &Syl) -> Vec<char> {
        let tone = usize::from(s.tone.clamp(1, 5)) - 1;
        match self {
            Layout::Zhuyin => {
                let letters = s.zhuyin_parts().0;
                letters.chars().chain([[' ', 'ˊ', 'ˇ', 'ˋ', '˙'][tone]]).collect()
            }
            Layout::Pinyin => s.base.chars().chain([['1', '2', '3', '4', '5'][tone]]).collect(),
        }
    }
    pub fn parts(self, w: &str, syl: &[Syl]) -> Vec<Part> {
        if w.chars().filter(|c| is_han(*c)).count() != syl.len() {
            return vec![Part { w: w.into(), keys: syl.iter().flat_map(|s| self.keys(s)).collect() }];
        }
        let mut next = syl.iter();
        w.chars()
            .map(|c| {
                let keys = if is_han(c) { next.next().map(|s| self.keys(s)).unwrap_or_default() } else { vec![] };
                Part { w: c.to_string(), keys }
            })
            .collect()
    }
    /// The symbol a key of the real keyboard types.
    pub fn read(self, e: &Event) -> Option<char> {
        let typed = e.key.chars().next().filter(|_| e.key.chars().count() == 1);
        match self {
            // The place of the key counts, not the letter on it.
            Layout::Zhuyin => from_code(&e.code).or_else(|| if e.code.is_empty() { from_latin(typed?) } else { None }),
            Layout::Pinyin => {
                // With a zhuyin layout switched on, the key gives a zhuyin letter, and its
                // place tells which Latin letter was meant.
                let place = || e.code.strip_prefix("Key").or(e.code.strip_prefix("Digit")).and_then(|s| s.chars().next());
                let c = typed.filter(|c| c.is_ascii_alphanumeric() || *c == 'ü').or_else(place)?.to_ascii_lowercase();
                match c {
                    'v' => Some('ü'),
                    'a'..='z' | 'ü' | '1'..='5' => Some(c),
                    _ => None,
                }
            }
        }
    }
    /// The Latin letter or name printed on the key.
    pub fn cap(self, c: char) -> String {
        match (self, c) {
            (Layout::Zhuyin, ' ') => "space bar".into(),
            (Layout::Zhuyin, _) => {
                let key = ROWS.into_iter().flatten().find(|k| k.zhuyin == c);
                key.map(|k| k.latin.to_uppercase().to_string()).unwrap_or_default()
            }
            (Layout::Pinyin, 'ü') => "V".into(),
            (Layout::Pinyin, _) => c.to_uppercase().to_string(),
        }
    }
}

/// The symbol as it is shown. Tones have their mark in both layouts.
pub fn shown(c: char) -> char {
    match c {
        ' ' | '1' => 'ˉ',
        '2' => 'ˊ',
        '3' => 'ˇ',
        '4' => 'ˋ',
        '5' => '˙',
        c => c,
    }
}

/// The symbol on the screen. The font has no mark for the first tone, so the styles draw it.
pub fn symbol(c: char) -> Node<Msg> {
    el("b").class_if(c.is_ascii_alphabetic() || c == 'ü', "kt-abc").class_if(shown(c) == 'ˉ', "kt-first").text(shown(c).to_string())
}

/// The symbol inside an English sentence.
pub fn named(c: char) -> Node<Msg> {
    match c {
        _ if is_tone(c) => span().text(format!("the {}", spoken(c))),
        'ㄅ'..='ㄩ' => span().zh().text(c.to_string()),
        _ => strong(c.to_string()),
    }
}

/// The symbol as it is read out.
pub fn spoken(c: char) -> String {
    match shown(c) {
        'ˉ' => "first tone".into(),
        'ˊ' => "second tone".into(),
        'ˇ' => "third tone".into(),
        'ˋ' => "fourth tone".into(),
        '˙' => "neutral tone".into(),
        c => c.to_string(),
    }
}

pub fn is_tone(c: char) -> bool {
    "ˉˊˇˋ˙".contains(shown(c))
}

/// The page of the narrow zhuyin keyboard that has this key: true for finals and tones.
/// ㄧ ㄨ ㄩ are on both.
pub fn page(c: char) -> Option<bool> {
    match c {
        'ㄅ'..='ㄙ' => Some(false),
        'ㄧ' | 'ㄨ' | 'ㄩ' => None,
        _ => Some(true),
    }
}

/// The keyboard on the screen. Its keys also answer to the real keyboard when nothing in the
/// applet has the focus, for example right after the page was loaded.
pub fn board(vx: &Vx, layout: Layout, keys: &Keys, off: bool) -> Node<Msg> {
    let mut n = match layout {
        Layout::Zhuyin => typed::keyboard(vx, keys, Msg::Board),
        Layout::Pinyin => pinyin(vx, keys),
    };
    each(&mut n, &mut |e| {
        if e.tag != "button" {
            return;
        }
        // After a press with the mouse the key keeps the focus. Space has to type the first
        // tone then, and not press the same key again.
        e.on.push((
            On::Key,
            Handler::Call(Rc::new(move |e: &Event| if e.key == " " && !e.command { Msg::from_key(layout, e) } else { None })),
        ));
        if off {
            e.attrs.push(("disabled", "".into()));
        }
        let real = e.get("id").and_then(|id| ROWS.into_iter().flatten().chain([&SPACE]).find(|k| id == zhuyin_id(k.zhuyin)));
        if let (Layout::Zhuyin, Some(k)) = (layout, real) {
            e.attrs.push(("data-hotkey", k.latin.to_string().into()));
        }
    });
    n
}

/// The id that the zhuyin keyboard of the kit gives to a key.
fn zhuyin_id(c: char) -> String {
    if c == ' ' { "key-first".into() } else { format!("key-{:x}", c as u32) }
}

fn each(n: &mut Node<Msg>, f: &mut impl FnMut(&mut El<Msg>)) {
    if let Node::El(e) = n {
        f(e);
        e.kids.iter_mut().for_each(|k| each(k, f));
    }
}

/// Keys for pinyin. A wide screen has the order of a US keyboard. A narrow one has the
/// letters in the order of the alphabet, because eleven keys in a row would be too small.
fn pinyin(vx: &Vx, keys: &Keys) -> Node<Msg> {
    let wide = vx.width >= 560.0;
    let key = |c: char| {
        button()
            .class("key")
            .class_if(is_tone(c), "tone")
            .class_if(keys.hint == Some(c), "hint")
            .class_if(keys.down == Some(c), "down")
            .id(format!("key-{:x}", c as u32))
            .aria(if is_tone(c) { format!("{} {}", shown(c), spoken(c)) } else { c.to_string() })
            .kid(
                span()
                    .class_if(is_tone(c), "zh")
                    .class_if(c == '1', "kt-first")
                    .attr_if(is_tone(c), "lang", "zh-Hant-TW")
                    .hidden_from_readers()
                    .text(shown(c).to_string()),
            )
            .kid(when(wide && (is_tone(c) || c == 'ü'), || span().class("cap").hidden_from_readers().text(Layout::Pinyin.cap(c))))
            .attr("data-hotkey", if c == 'ü' { "v".into() } else { c.to_string() })
            .on_click(Msg::Press(c))
    };
    let back = || button().class("key").id("key-back").aria("Delete").kid(icon("undo")).on_click(Msg::Back);
    let row = |n: usize, s: &str| div().style(format!("--n:{n}")).kids(s.chars().map(key));
    let all = div().class("keys-zy kt-latin").role("group").aria("Pinyin keys");
    if wide {
        return all.kids([row(5, "12345"), row(10, "qwertyuiop"), row(10, "asdfghjkl"), row(10, "zxcübnm").kid(back())]);
    }
    all.class("paged").kids([
        row(6, "abcdef"),
        row(6, "ghijkl"),
        row(6, "mnopqr"),
        row(6, "stuüwx"),
        row(3, "yz").kid(back()),
        row(5, "12345"),
    ])
}

/// A small picture of the keyboard with some keys marked.
pub fn map(layout: Layout, marked: &[char]) -> Node<Msg> {
    let rows: Vec<Vec<char>> = match layout {
        Layout::Zhuyin => ROWS.iter().map(|r| r.iter().map(|k| k.zhuyin).collect()).chain([vec![SPACE.zhuyin]]).collect(),
        Layout::Pinyin => ["12345", "qwertyuiop", "asdfghjkl", "zxcübnm"].iter().map(|r| r.chars().collect()).collect(),
    };
    let names: Vec<String> = marked.iter().map(|c| spoken(*c)).collect();
    div().class("kt-map").zh().role("img").aria(format!("Keyboard with the slow keys marked: {}", names.join(", "))).kids(
        rows.into_iter().enumerate().map(|(i, r)| {
            div().style(format!("--shift:{i}")).kids(
                r.into_iter().map(|c| {
                    el("i").class_if(marked.contains(&c), "slow").class_if(c == ' ', "space").hidden_from_readers().kid(symbol(c))
                }),
            )
        }),
    )
}
