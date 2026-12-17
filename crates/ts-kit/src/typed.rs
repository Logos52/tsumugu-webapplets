//! A typed answer: a text field, and a zhuyin keyboard on the screen for learners whose
//! device has none.

use ts_core::prelude::*;
use ts_lang::keyboard::{Composer, ROWS};

#[derive(Clone, Debug, Default)]
pub struct Typed {
    pub text: String,
    /// The zhuyin keyboard is open.
    pub keys: bool,
    /// On a narrow screen the keyboard has two pages. True shows the second one.
    finals: bool,
    composer: Composer,
    /// The text before the syllable that is being put together.
    before: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypedMsg {
    Text(String),
    Key(char),
    Back,
    Page,
    /// Opens or closes the zhuyin keyboard.
    Keys,
}

/// How the field looks.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub label: Str,
    pub hint: Str,
    /// The answer is in characters or zhuyin, so the field uses the Chinese font.
    pub zh: bool,
    /// Offer the zhuyin keyboard.
    pub keys: bool,
    /// Several lines.
    pub long: bool,
    pub off: bool,
    pub mark: Option<bool>,
}

impl Look {
    pub fn new(label: impl Into<Str>) -> Look {
        Look { label: label.into(), ..Look::default() }
    }
    pub fn hint(mut self, s: impl Into<Str>) -> Self {
        self.hint = s.into();
        self
    }
    pub fn zh(mut self) -> Self {
        self.zh = true;
        self
    }
    pub fn keys(mut self) -> Self {
        self.keys = true;
        self
    }
    pub fn long(mut self) -> Self {
        self.long = true;
        self
    }
    pub fn off(mut self, yes: bool) -> Self {
        self.off = yes;
        self
    }
    /// After checking: colours the field green or red.
    pub fn mark(mut self, ok: Option<bool>) -> Self {
        self.mark = ok;
        self
    }
}

impl Typed {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }
    /// Empties the field for the next item. The keyboard stays open when it was open.
    pub fn clear(&mut self) {
        *self = Typed { keys: self.keys, ..Typed::default() };
    }
    pub fn update(&mut self, m: TypedMsg) {
        match m {
            TypedMsg::Text(t) => {
                self.before = t.clone();
                self.composer.clear();
                self.text = t;
            }
            TypedMsg::Key(c) => {
                if self.composer.is_empty() {
                    self.before = self.text.clone();
                }
                match self.composer.push(c) {
                    Some(s) => {
                        // First tone has no mark, so a space keeps the syllables apart.
                        self.before.push_str(&s);
                        self.before.push(' ');
                        self.composer.clear();
                        self.finals = false;
                    }
                    None => self.finals = !self.composer.is_empty(),
                }
                self.text = format!("{}{}", self.before, self.composer.text());
            }
            TypedMsg::Back => {
                if self.composer.backspace() {
                    self.text = format!("{}{}", self.before, self.composer.text());
                    self.finals = !self.composer.is_empty();
                } else {
                    let t = self.text.trim_end().to_string();
                    self.text = t.chars().take(t.chars().count().saturating_sub(1)).collect();
                    self.before = self.text.clone();
                }
            }
            TypedMsg::Page => self.finals = !self.finals,
            TypedMsg::Keys => self.keys = !self.keys,
        }
    }

    pub fn view<M: Clone + 'static>(&self, vx: &Vx, look: Look, wrap: impl Fn(TypedMsg) -> M + Clone + 'static) -> Node<M> {
        let w = wrap.clone();
        let input = if look.long { area(look.label.clone(), self.text.clone()) } else { field(look.label.clone(), self.text.clone()) };
        let mark = match look.mark {
            Some(true) => "right",
            Some(false) => "wrong",
            None => "",
        };
        let input = input
            .id("answer")
            .class(mark)
            .attr_if(look.zh, "lang", "zh-Hant-TW")
            .attr_if(!look.hint.is_empty(), "placeholder", look.hint)
            .attr_if(look.off, "readonly", "")
            .on_input(move |t| w(TypedMsg::Text(t)));
        let open = look.keys && self.keys && !look.off;
        div()
            .class("col wide field")
            .kid(el("label").attr("for", "answer").text(look.label))
            .kid(input)
            .kid(when(look.keys && !look.off, || {
                div().class("row mid").kid(
                    btn(if self.keys { "Hide zhuyin keys" } else { "Show zhuyin keys" })
                        .class("quiet")
                        .id("keys")
                        .attr("aria-expanded", if self.keys { "true" } else { "false" })
                        .on_click(wrap(TypedMsg::Keys)),
                )
            }))
            .kid(when(open, || keyboard(vx, &Keys { finals: self.finals, ..Keys::default() }, wrap)))
    }
}

/// State of the on-screen keyboard.
#[derive(Clone, Copy, Debug, Default)]
pub struct Keys {
    /// Which page a narrow screen shows: true for finals and tones.
    pub finals: bool,
    /// The key to press next, shown in colour.
    pub hint: Option<char>,
    /// A key that is down on the real keyboard.
    pub down: Option<char>,
}

/// Narrower than this, the standard layout would have keys smaller than a finger.
const STANDARD: f32 = 560.0;

fn name_of(c: char) -> String {
    match c {
        ' ' => "first tone".into(),
        'ˊ' => "ˊ second tone".into(),
        'ˇ' => "ˇ third tone".into(),
        'ˋ' => "ˋ fourth tone".into(),
        '˙' => "˙ neutral tone".into(),
        c => c.to_string(),
    }
}

/// The zhuyin keyboard. A wide screen shows the standard Taiwan layout with the Latin letter
/// of each key; a narrow one shows initials first, then finals and tones, with large keys.
pub fn keyboard<M: Clone + 'static>(vx: &Vx, keys: &Keys, wrap: impl Fn(TypedMsg) -> M + Clone + 'static) -> Node<M> {
    let key = |c: char, cap: Option<char>| {
        let tone = matches!(c, ' ' | 'ˊ' | 'ˇ' | 'ˋ' | '˙');
        let shown = if c == ' ' { "ˉ".to_string() } else { c.to_string() };
        button()
            .class("key")
            .class_if(tone, "tone")
            .class_if(keys.hint == Some(c), "hint")
            .class_if(keys.down == Some(c), "down")
            .id(format!("key-{}", if c == ' ' { "first".to_string() } else { format!("{:x}", c as u32) }))
            .attr("lang", "zh-Hant-TW")
            .aria(name_of(c))
            .kid(span().hidden_from_readers().text(shown))
            .kid(match cap {
                Some(l) => span().class("cap").hidden_from_readers().text(l.to_uppercase().to_string()),
                None => empty(),
            })
            .on_click(wrap(TypedMsg::Key(c)))
    };
    let back = button().class("key").id("key-back").aria("Delete").kid(icon("undo")).on_click(wrap(TypedMsg::Back));
    let row = |n: usize, kids: Vec<Node<M>>| div().style(format!("--n:{n}")).kids(kids);
    let all = div().class("keys-zy").role("group").aria("Zhuyin keys");
    if vx.width >= STANDARD {
        let rows = ROWS.iter().map(|r| row(11, r.iter().map(|k| key(k.zhuyin, Some(k.latin))).collect()));
        let space = key(' ', None).class("bar").aria("first tone, space bar");
        return all.kids(rows).kid(row(11, vec![space, back.class("end-key")]));
    }
    const FIRST: [&str; 4] = ["ㄅㄆㄇㄈㄉㄊ", "ㄋㄌㄍㄎㄏㄐ", "ㄑㄒㄓㄔㄕㄖ", "ㄗㄘㄙㄧㄨㄩ"];
    const SECOND: [&str; 4] = ["ㄧㄨㄩㄚㄛㄜ", "ㄝㄞㄟㄠㄡㄢ", "ㄣㄤㄥㄦ", " ˊˇˋ˙"];
    let page = if keys.finals { SECOND } else { FIRST };
    let turn = button()
        .class("key")
        .id("key-page")
        .aria(if keys.finals { "Show initials ㄅㄆㄇ" } else { "Show finals and tones ㄚㄛㄜˇ" })
        .attr("lang", "zh-Hant-TW")
        .kid(span().hidden_from_readers().text(if keys.finals { "ㄅㄆㄇ" } else { "ㄚㄛˇ" }))
        .on_click(wrap(TypedMsg::Page));
    all.class("paged").kids(page.iter().map(|r| row(6, r.chars().map(|c| key(c, None)).collect()))).kid(row(2, vec![turn, back]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(t: &mut Typed, s: &str) {
        for c in s.chars() {
            t.update(TypedMsg::Key(c));
        }
    }

    #[test]
    fn keys_build_syllables() {
        let mut t = Typed::default();
        press(&mut t, "ㄓㄨㄛ");
        assert_eq!(t.text, "ㄓㄨㄛ");
        press(&mut t, " ㄗ˙");
        assert_eq!(
            ts_lang::syllable::parse_zhuyin(&t.text).map(|s| s.iter().map(Syl::pinyin).collect::<Vec<_>>()),
            Some(vec!["zhuō".into(), "zi".into()])
        );
        t.update(TypedMsg::Text("ma3".into()));
        assert_eq!(t.text, "ma3");
        t.update(TypedMsg::Back);
        assert_eq!(t.text, "ma");
    }

    #[test]
    fn back_takes_the_last_symbol_first() {
        let mut t = Typed::default();
        press(&mut t, "ㄇㄚˇㄕ");
        t.update(TypedMsg::Back);
        assert_eq!(t.text.trim(), "ㄇㄚˇ");
        t.update(TypedMsg::Back);
        assert_eq!(t.text, "ㄇㄚ");
    }
}
