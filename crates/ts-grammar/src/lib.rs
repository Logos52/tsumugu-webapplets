mod measures;
mod pattern;
mod words;

use measures::Measures;
use pattern::{Compiler, Pattern, Slots};
use ts_packs::CheckerPack;
use words::{Classes, Token, Words};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub start: usize,
    pub end: usize,
    pub rule: String,
    pub why: String,
}

#[derive(Debug)]
struct Rule {
    id: String,
    why: String,
    find: Vec<Pattern>,
    not: Vec<Pattern>,
}

#[derive(Debug)]
pub struct Checker {
    words: Words,
    measures: Measures,
    rules: Vec<Rule>,
    loose: Classes,
}

const FULL: usize = 200;
const MEASURE: &str = "measure";

impl Checker {
    pub fn new(pack: &CheckerPack) -> Result<Self, String> {
        let words = Words::new(pack)?;
        let measures = Measures::new(&pack.measures, &words)?;
        let parts = pack.parts.iter().map(|p| (p.name.as_str(), p.find.as_str())).collect();
        let compiler = Compiler { words: &words, parts };
        let mut rules = Vec::new();
        let mut faults = Vec::new();
        for rule in &pack.rules {
            let mut compile = |list: &[String]| -> Vec<Pattern> {
                let mut fault = |e| faults.push(format!("{}: {e}", rule.id));
                list.iter().map(|p| compiler.compile(p)).filter_map(|p| p.map_err(&mut fault).ok()).collect()
            };
            let (find, not) = (compile(&rule.find), compile(&rule.not));
            rules.push(Rule { id: rule.id.clone(), why: rule.why.clone(), find, not });
        }
        if !faults.is_empty() {
            return Err(faults.join("\n"));
        }
        let loose = words.class("conj").ok_or("no class conj")?;
        Ok(Checker { words, measures, rules, loose })
    }

    pub fn check(&self, text: &str) -> Vec<Mark> {
        let chars: Vec<char> = text.chars().collect();
        let written = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
        let mut out = Vec::new();
        for tokens in self.words.sentences(text).iter().flat_map(|s| s.chunks(FULL)) {
            let mut found = Vec::new();
            for (order, rule) in self.rules.iter().enumerate() {
                if rule.id == MEASURE {
                    for w in self.measures.wrong(tokens) {
                        let why = rule.why.replace("{1}", &w.noun).replace("{2}", &w.good).replace("{3}", &w.said);
                        found.push((order, mark(tokens, w.from, w.to, rule, why)));
                    }
                }
                self.find(rule, tokens, |slots| {
                    found.push((
                        order,
                        mark(
                            tokens,
                            slots[0],
                            slots[1],
                            rule,
                            reason(&rule.why, slots, |a, b| written(tokens[a].start, tokens[b - 1].end)),
                        ),
                    ));
                });
            }
            found.sort_by_key(|(order, m)| (*order, m.start));
            let mut kept: Vec<Mark> = Vec::new();
            for (_, m) in found {
                if kept.iter().all(|k| m.end <= k.start || m.start >= k.end) {
                    kept.push(m);
                }
            }
            kept.sort_by_key(|m| m.start);
            out.append(&mut kept);
        }
        out
    }

    pub fn cut(&self, text: &str) -> Vec<String> {
        self.words.split(text)
    }

    fn find(&self, rule: &Rule, tokens: &[Token], mut hit: impl FnMut(&Slots)) {
        let fits: Vec<&Pattern> = rule.find.iter().filter(|p| p.may_fit(tokens)).collect();
        if fits.is_empty() {
            return;
        }
        for from in 0..tokens.len() {
            let Some(slots) = fits.iter().find_map(|p| p.at(tokens, self.loose, from)) else {
                continue;
            };
            let (a, b) = (slots[0], slots[1].min(tokens.len()));
            if a >= b || glued(tokens, from, b) {
                continue;
            }
            let clause_start = (0..from).rev().find(|i| tokens[*i].stop).map_or(0, |i| i + 1);
            let clause_end = (b..tokens.len()).find(|i| tokens[*i].stop).unwrap_or(tokens.len());
            if !rule.not.iter().any(|p| p.within(tokens, self.loose, clause_start, clause_end)) {
                hit(&slots);
            }
        }
    }
}

fn glued(tokens: &[Token], from: usize, to: usize) -> bool {
    let odd = |i: usize| tokens.get(i).is_some_and(|t| t.classes & 2 != 0);
    (from..=to).any(odd) || from > 0 && odd(from - 1)
}

fn mark(tokens: &[Token], from: usize, to: usize, rule: &Rule, why: String) -> Mark {
    let to = to.min(tokens.len());
    Mark { start: tokens[from].start, end: tokens[to - 1].end, rule: rule.id.clone(), why }
}

fn reason(why: &str, slots: &Slots, written: impl Fn(usize, usize) -> String) -> String {
    let mut out = why.to_string();
    for n in 1..slots.len() / 2 {
        let (a, b) = (slots[n * 2], slots[n * 2 + 1]);
        if a < b && b != usize::MAX {
            let said = written(a, b);
            let said = said.trim();
            let (first, rest) = said.split_at(said.chars().next().map_or(0, char::len_utf8));
            for (slot, part) in [("", said), (":first", first), (":rest", rest)] {
                out = out.replace(&format!("{{{n}{slot}}}"), part);
            }
        }
    }
    close(&out)
}

fn close(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let han = |i: usize| chars.get(i).is_some_and(|c| ('\u{3400}'..='\u{9fff}').contains(c));
    let kept = |(i, c): (usize, &char)| (*c != ' ' || i == 0 || !han(i - 1) || !han(i + 1)).then_some(*c);
    chars.iter().enumerate().filter_map(kept).collect()
}
