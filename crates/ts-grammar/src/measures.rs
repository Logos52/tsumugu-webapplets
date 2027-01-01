use crate::words::{Classes, Token, Words};
use std::collections::HashMap;
use ts_packs::MeasureGroup;

#[derive(Debug, Default)]
pub(crate) struct Measures {
    of: HashMap<String, Vec<String>>,
    number: Classes,
    this: Classes,
    kind: Classes,
    any: Classes,
    describes: Classes,
    noun: Classes,
    place: Classes,
}

pub(crate) struct Wrong {
    pub from: usize,
    pub to: usize,
    pub noun: String,
    pub good: String,
    pub said: String,
}

impl Measures {
    pub fn new(groups: &[MeasureGroup], words: &Words) -> Result<Self, String> {
        let class = |name: &str| words.class(name).ok_or_else(|| format!("no class {name}"));
        let mut of = HashMap::new();
        for group in groups {
            let with: Vec<String> = group.with.split_whitespace().map(|w| words.normal(w)).collect();
            for noun in group.nouns.split_whitespace() {
                of.insert(words.normal(noun), with.clone());
            }
        }
        Ok(Measures {
            of,
            number: class("num")?,
            this: class("this")?,
            kind: class("mk")?,
            any: class("m")?,
            describes: class("adj")? | class("color")? | class("deg")?,
            noun: class("n")?,
            place: class("loc")?,
        })
    }

    pub fn wrong(&self, tokens: &[Token]) -> Vec<Wrong> {
        (1..tokens.len()).filter_map(|i| self.wrong_at(tokens, i)).collect()
    }

    fn wrong_at(&self, tokens: &[Token], i: usize) -> Option<Wrong> {
        let said = &tokens[i];
        let before = &tokens[i - 1];
        if said.classes & self.kind == 0 || before.classes & (self.number | self.this) == 0 {
            return None;
        }
        if i > 1 && tokens[i - 2].w == "第" {
            return None;
        }
        let mut nouns: Vec<&Token> = Vec::new();
        let mut k = i + 1;
        while let Some(t) = tokens.get(k) {
            if self.of.contains_key(&t.w) {
                nouns.push(t);
            } else if !(t.classes & self.describes != 0 || t.w == "的" && k > i + 1) {
                break;
            }
            k += 1;
        }
        let noun = *nouns.last()?;
        if tokens[k - 1].start != noun.start {
            return None;
        }
        if tokens
            .get(k)
            .is_some_and(|t| t.classes & (self.noun | self.place | self.any | 2) != 0 || ["的", "、", "和", "跟"].contains(&t.w.as_str()))
        {
            return None;
        }
        let fits = |n: &Token| {
            let with = &self.of[&n.w];
            with.contains(&said.w) || said.w == "個" && !with.iter().any(|m| m == "!")
        };
        if nouns.iter().any(|n| fits(n)) {
            return None;
        }
        let good: Vec<&str> = self.of[&noun.w].iter().map(String::as_str).filter(|m| *m != "!").take(1).collect();
        Some(Wrong { from: i - 1, to: k, noun: noun.w.clone(), good: good.concat(), said: said.w.clone() })
    }
}
