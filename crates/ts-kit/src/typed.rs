use ts_core::prelude::*;
use ts_lang::keyboard::{Composer, ROWS};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Typed {
    pub text: String,

    pub keys: bool,

    #[serde(skip)]
    finals: bool,
    #[serde(skip)]
    composer: Composer,

    #[serde(skip)]
    before: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypedMsg {
    Text(String),
    Key(char),
    Back,
    Page,

    Keys,
}

#[derive(Clone, Debug, Default)]
pub struct Look {
    pub label: Str,
    pub hint: Str,

    pub zh: bool,

    pub keys: bool,

    pub long: bool,

    pub boxed: bool,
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
    pub fn boxed(mut self) -> Self {
        (self.long, self.boxed) = (true, true);
        self
    }
    pub fn off(mut self, yes: bool) -> Self {
        self.off = yes;
        self
    }

    pub fn mark(mut self, ok: Option<bool>) -> Self {
        self.mark = ok;
        self
    }
}

impl Typed {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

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
        let open = look.keys && self.keys && !look.off;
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
            .attr_if(!look.hint.is_empty() && !look.boxed, "placeholder", look.hint.clone())
            .attr_if(look.off, "readonly", "")
            .attr_if(open, "inputmode", "none")
            .on_input(move |t| w(TypedMsg::Text(t)));
        let keys = when(look.keys && !look.off, || {
            let name = match (self.keys, look.boxed) {
                (true, _) => "Hide Zhuyin keys",
                (false, true) => "Zhuyin keys",
                (false, false) => "Show Zhuyin keys",
            };
            let b = if look.boxed { button().class("zk").kid(icon("keyboard")).text(name) } else { btn(name).class("quiet") };
            b.id("keys").attr("aria-expanded", if self.keys { "true" } else { "false" }).on_click(wrap(TypedMsg::Keys))
        });
        let all = div().class("col wide field").kid(el("label").attr("for", "answer").text(look.label));
        let all = if look.boxed {
            let input = input.attr("rows", "2").attr_if(!look.hint.is_empty(), "aria-describedby", "answer-hint");
            let hint = when(!look.hint.is_empty(), || span().id("answer-hint").text(look.hint));
            all.kid(div().class("write").attr("data-typing", "").kid(input).kid(div().class("foot").kid(keys).kid(hint)))
        } else {
            all.kid(input).kid(when(look.keys && !look.off, || div().class("row mid").kid(keys)))
        };
        all.kid(when(open, || keyboard(vx, &Keys { finals: self.finals, ..Keys::default() }, wrap)))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Keys {
    pub finals: bool,

    pub hint: Option<char>,

    pub down: Option<char>,
}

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
    let back = button().class("key").id("key-back").aria("Delete").kid(icon("delete")).on_click(wrap(TypedMsg::Back));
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
