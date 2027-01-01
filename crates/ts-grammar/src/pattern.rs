use crate::words::{Classes, Token, Words};
use std::collections::BTreeMap;

pub(crate) const SLOTS: usize = 10;
pub(crate) type Slots = [usize; SLOTS];
const STEPS: u32 = 20_000;
const MARKS: [&str; 5] = ["，", "、", "？", "。", "！"];

#[derive(Debug, Default)]
struct Set {
    any: bool,
    marks: bool,
    flip: bool,
    classes: Classes,
    words: Vec<String>,
    not_classes: Classes,
    not_words: Vec<String>,
    same_as: Option<usize>,
}

#[derive(Debug)]
enum Op {
    One(Set),
    Split(usize, usize),
    Jump(usize),
    Save(usize),
    Start,
    LooseStart,
    End,
    First,
    Last,
    Before(bool, Set),
    Look(bool, usize),
    Done,
}

#[derive(Debug)]
pub(crate) struct Pattern {
    ops: Vec<Op>,
    needs: Vec<usize>,
}

pub(crate) struct Compiler<'a> {
    pub words: &'a Words,
    pub parts: BTreeMap<&'a str, &'a str>,
}

impl Compiler<'_> {
    pub fn compile(&self, text: &str) -> Result<Pattern, String> {
        let mut ops = Vec::new();
        let pieces: Vec<&str> = text.split_whitespace().collect();
        let used = self.sequence(&pieces, &mut ops)?;
        if used != pieces.len() {
            return Err(format!("{text}: a bracket too many"));
        }
        ops.push(Op::Done);
        let needs = needs(&ops);
        Ok(Pattern { ops, needs })
    }

    fn sequence(&self, pieces: &[&str], ops: &mut Vec<Op>) -> Result<usize, String> {
        let mut i = 0;
        while i < pieces.len() {
            let piece = pieces[i];
            if piece.starts_with(')') || piece == "/" {
                return Ok(i);
            }
            i += 1;
            let op = match piece {
                "^" => Op::Start,
                "^^" => Op::LooseStart,
                "$" => Op::End,
                "^s" => Op::First,
                "$s" => Op::Last,
                "[" => Op::Save(0),
                "]" => Op::Save(1),
                "(" | ">(" | ">!(" => {
                    let inside = ops.len();
                    let close = closing(&pieces[i..]).ok_or_else(|| format!("{}: a bracket is open", pieces.join(" ")))?;
                    let (quantity, slot) = kept(&pieces[i + close][1..])?;
                    let inside = if let Some(n) = slot {
                        ops.push(Op::Save(n * 2));
                        inside + 1
                    } else {
                        inside
                    };
                    if piece != "(" {
                        ops.push(Op::Look(piece == ">(", 0));
                    }
                    i += self.group(&pieces[i..], ops)? + 1;
                    if piece == "(" {
                        repeat(ops, inside, quantity)?;
                    } else {
                        ops.push(Op::Done);
                        let end = ops.len();
                        if let Op::Look(_, to) = &mut ops[inside] {
                            *to = end;
                        }
                    }
                    if let Some(n) = slot {
                        ops.push(Op::Save(n * 2 + 1));
                    }
                    continue;
                }
                _ => {
                    self.item(piece, ops)?;
                    continue;
                }
            };
            ops.push(op);
        }
        Ok(i)
    }

    fn group(&self, pieces: &[&str], ops: &mut Vec<Op>) -> Result<usize, String> {
        let mut i = 0;
        let mut jumps = Vec::new();
        loop {
            let split = ops.len();
            ops.push(Op::Split(split + 1, split + 1));
            i += self.sequence(&pieces[i..], ops)?;
            match pieces.get(i) {
                Some(&"/") => {
                    jumps.push(ops.len());
                    ops.push(Op::Jump(0));
                    let next = ops.len();
                    ops[split] = Op::Split(split + 1, next);
                    i += 1;
                }
                Some(_) => {
                    let end = ops.len();
                    for j in jumps {
                        ops[j] = Op::Jump(end);
                    }
                    return Ok(i);
                }
                None => return Err(format!("{}: a bracket is open", pieces.join(" "))),
            }
        }
    }

    fn item(&self, piece: &str, ops: &mut Vec<Op>) -> Result<(), String> {
        for (sign, want) in [("<!", false), ("<", true)] {
            if let Some(rest) = piece.strip_prefix(sign) {
                ops.push(Op::Before(want, self.set(rest)?));
                return Ok(());
            }
        }
        for (sign, want) in [(">!", false), (">", true)] {
            if let Some(rest) = piece.strip_prefix(sign) {
                let at = ops.len();
                ops.push(Op::Look(want, at + 3));
                ops.push(Op::One(self.set(rest)?));
                ops.push(Op::Done);
                return Ok(());
            }
        }
        let (piece, slot) = match piece.rfind('=') {
            Some(at) => (&piece[..at], kept(&piece[at..])?.1),
            None => (piece, None),
        };
        let (body, quantity) = match piece.chars().last() {
            Some('?' | '*' | '+') if piece.len() > 1 => piece.split_at(piece.len() - 1),
            _ => (piece, ""),
        };
        if let Some(n) = slot {
            ops.push(Op::Save(n * 2));
        }
        let from = ops.len();
        if let Some(name) = body.strip_prefix('@').filter(|n| !n.contains('|')) {
            let part = self.parts.get(name).ok_or_else(|| format!("no part {name}"))?;
            let pieces: Vec<&str> = part.split_whitespace().chain([")"]).collect();
            self.group(&pieces, ops)?;
        } else if self.is_simple(body) {
            ops.push(Op::One(self.set(body)?));
        } else {
            let mut ways: Vec<String> = Vec::new();
            let (yes, no) = body.split_once('-').map_or((body, None), |(a, b)| (a, Some(b)));
            let (simple, other): (Vec<&str>, Vec<&str>) = yes.split('|').partition(|n| self.is_simple(n));
            if !simple.is_empty() {
                let names = simple.join("|");
                ways.push(no.map_or(names.clone(), |no| format!("{names}-{no}")));
            }
            for name in other {
                let way = if name.is_ascii() { name.to_string() } else { self.words.split(name).join(" ") };
                if way == body {
                    return Err(format!("{name} is in no word list"));
                }
                ways.push(way);
            }
            let text = ways.join(" / ");
            let pieces: Vec<&str> = text.split_whitespace().chain([")"]).collect();
            self.group(&pieces, ops)?;
        }
        repeat(ops, from, quantity)?;
        if let Some(n) = slot {
            ops.push(Op::Save(n * 2 + 1));
        }
        Ok(())
    }

    fn is_simple(&self, body: &str) -> bool {
        let yes = body.trim_start_matches('~').split('-').next().unwrap_or(body);
        yes.split('|').all(|n| {
            !(n.starts_with('@') || n == "$" || n == "^")
                && (n.is_ascii() || MARKS.contains(&n) || self.words.contains(&self.words.normal(n)))
        })
    }

    fn set(&self, text: &str) -> Result<Set, String> {
        let mut set = Set::default();
        let (flip, text) = match text.strip_prefix('~') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        set.flip = flip;
        let (yes, no) = text.split_once('-').unwrap_or((text, ""));
        for name in yes.split('|') {
            match name {
                "_" => set.any = true,
                "." => {
                    set.any = true;
                    set.marks = true;
                }
                _ if MARKS.contains(&name) => {
                    set.marks = true;
                    set.words.push(name.into());
                }
                _ if name.starts_with('\\') => {
                    set.same_as = Some(name[1..].parse().map_err(|_| format!("{name}: no number"))?);
                }
                _ => self.put(name, &mut set.classes, &mut set.words)?,
            }
        }
        for name in no.split('|').filter(|n| !n.is_empty()) {
            self.put(name, &mut set.not_classes, &mut set.not_words)?;
        }
        set.words.sort();
        set.not_words.sort();
        Ok(set)
    }

    fn put(&self, name: &str, classes: &mut Classes, words: &mut Vec<String>) -> Result<(), String> {
        if name.is_ascii() {
            *classes |= self.words.class(name).ok_or_else(|| format!("no class {name}"))?;
        } else {
            let w = self.words.normal(name);
            if !self.words.contains(&w) {
                return Err(format!("{name} is in no word list"));
            }
            words.push(w);
        }
        Ok(())
    }
}

fn closing(pieces: &[&str]) -> Option<usize> {
    let mut open = 0;
    pieces.iter().position(|p| {
        if p.ends_with('(') {
            open += 1;
        } else if p.starts_with(')') {
            open -= 1;
        }
        open < 0
    })
}

fn kept(after: &str) -> Result<(&str, Option<usize>), String> {
    let Some((quantity, n)) = after.split_once('=') else {
        return Ok((after, None));
    };
    match n.parse::<usize>() {
        Ok(n) if n > 0 && n * 2 + 1 < SLOTS => Ok((quantity, Some(n))),
        _ => Err(format!("{after}: only 1 to {} can be kept", SLOTS / 2 - 1)),
    }
}

fn repeat(ops: &mut Vec<Op>, from: usize, quantity: &str) -> Result<(), String> {
    match quantity {
        "" => {}
        "?" | "*" => {
            shift(ops, from);
            let end = ops.len() + 1 + usize::from(quantity == "*");
            ops.insert(from, Op::Split(from + 1, end));
            if quantity == "*" {
                ops.push(Op::Jump(from));
            }
        }
        "+" => {
            let end = ops.len() + 1;
            ops.push(Op::Split(from, end));
        }
        _ => return Err(format!("{quantity}: unknown after a bracket")),
    }
    Ok(())
}

fn shift(ops: &mut [Op], from: usize) {
    for op in &mut ops[from..] {
        match op {
            Op::Split(a, b) => {
                *a += 1;
                *b += 1;
            }
            Op::Jump(a) | Op::Look(_, a) => *a += 1,
            _ => {}
        }
    }
}

impl Set {
    fn has(&self, tokens: &[Token], at: usize, slots: &Slots) -> bool {
        let t = &tokens[at];
        if t.classes & 1 != 0 && !self.marks {
            return false;
        }
        let is = |words: &[String]| words.binary_search_by(|w| w.as_str().cmp(&t.w)).is_ok();
        let mut yes = self.any || t.classes & self.classes != 0 || is(&self.words);
        if let Some(n) = self.same_as {
            yes |= tokens.get(slots[n * 2]).is_some_and(|k| k.w == t.w);
        }
        yes &= t.classes & self.not_classes == 0 && !is(&self.not_words);
        yes != self.flip
    }
}

fn needs(ops: &[Op]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < ops.len() {
        match &ops[at] {
            Op::One(set) if set.same_as.is_none() => out.push(at),
            Op::Split(a, b) if *a <= at && *b == at + 1 => {}
            Op::Split(a, b) if a == b => {}
            Op::Split(..) => match (at..ops.len()).find(|i| closes(ops, at, *i)) {
                Some(end) => {
                    at = end;
                    continue;
                }
                None => return out,
            },
            Op::Jump(to) | Op::Look(_, to) => {
                at = *to;
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    out
}

fn closes(ops: &[Op], from: usize, at: usize) -> bool {
    at > from
        && ops[from..at].iter().all(|op| match op {
            Op::Split(a, b) => *a <= at && *b <= at,
            Op::Jump(a) | Op::Look(_, a) => *a <= at,
            _ => true,
        })
}

impl Pattern {
    pub fn may_fit(&self, tokens: &[Token]) -> bool {
        let none = [usize::MAX; SLOTS];
        self.needs.iter().all(|i| match &self.ops[*i] {
            Op::One(set) => (0..tokens.len()).any(|at| set.has(tokens, at, &none)),
            _ => true,
        })
    }

    pub fn at(&self, tokens: &[Token], loose: Classes, from: usize) -> Option<Slots> {
        let mut slots = [usize::MAX; SLOTS];
        let mut steps = STEPS;
        let end = self.run(tokens, loose, 0, from, &mut slots, &mut steps)?;
        if slots[0] == usize::MAX {
            slots[0] = from;
        }
        if slots[1] == usize::MAX {
            slots[1] = end;
        }
        Some(slots)
    }

    pub fn within(&self, tokens: &[Token], loose: Classes, from: usize, to: usize) -> bool {
        let from = if matches!(self.ops[0], Op::First) { 0 } else { from };
        (from..to).any(|i| self.at(tokens, loose, i).is_some_and(|s| s[0] < to))
    }

    fn run(&self, tokens: &[Token], loose: Classes, mut op: usize, mut at: usize, slots: &mut Slots, steps: &mut u32) -> Option<usize> {
        loop {
            *steps = steps.checked_sub(1)?;
            let stop_before = at == 0 || tokens[at - 1].stop;
            let good = match &self.ops[op] {
                Op::One(set) => {
                    let yes = at < tokens.len() && set.has(tokens, at, slots);
                    at += 1;
                    yes
                }
                Op::Split(a, b) => {
                    let kept = *slots;
                    if let Some(end) = self.run(tokens, loose, *a, at, slots, steps) {
                        return Some(end);
                    }
                    *slots = kept;
                    if a == b {
                        return None;
                    }
                    op = *b;
                    continue;
                }
                Op::Jump(to) => {
                    op = *to;
                    continue;
                }
                Op::Save(n) => {
                    slots[*n] = at;
                    true
                }
                Op::Start => stop_before,
                Op::LooseStart => stop_before || tokens[at - 1].classes & loose != 0,
                Op::End => at >= tokens.len() || tokens[at].stop,
                Op::First => at == 0,
                Op::Last => at >= tokens.len() || tokens[at].last,
                Op::Before(want, set) => (at > 0 && set.has(tokens, at - 1, slots)) == *want,
                Op::Look(want, to) => {
                    let mut own = *slots;
                    let yes = self.run(tokens, loose, op + 1, at, &mut own, steps).is_some();
                    if yes != *want {
                        return None;
                    }
                    op = *to;
                    continue;
                }
                Op::Done => return Some(at),
            };
            if !good {
                return None;
            }
            op += 1;
        }
    }
}
