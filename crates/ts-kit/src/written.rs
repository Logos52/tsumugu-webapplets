use crate::component::Make;
use crate::pad::Glyph;
use std::rc::Rc;
use ts_packs::CharInfo;

const OWN: [(&str, &str); 6] = [
    ("湖", "氵3 古5 月4"),
    ("街", "彳3 圭6 亍3"),
    ("術", "彳3 朮5 亍3"),
    ("衝", "彳3 重9 亍3"),
    ("衛", "彳3 韋9 亍3"),
    ("辦", "辛7 力2 辛7"),
];

const SAME: [(&str, &str); 10] = [
    ("牜", "牛"),
    ("𧾷", "足"),
    ("⺼", "月"),
    ("𦍌", "羊"),
    ("𥫗", "竹"),
    ("⻎", "辶"),
    ("𠆢", "人"),
    ("𠮠", "另"),
    ("户", "戶"),
    ("巳", "己"),
];

pub fn remade(c: &CharInfo, g: Rc<Glyph>) -> Rc<Glyph> {
    let own = OWN.iter().find(|(of, _)| *of == c.c);
    own.and_then(|(_, text)| Glyph::made(&g.c, g.data.clone(), Some(text))).unwrap_or(g)
}

pub fn of(c: &CharInfo, g: &Glyph) -> Option<Vec<Vec<usize>>> {
    let make: &Make = &g.make;
    let mut out: Vec<Vec<usize>> = vec![vec![]; c.parts.len()];
    let mut left = vec![];
    for own in &make.components {
        let name = SAME.iter().find(|(form, _)| *form == own.name).map_or(own.name.as_str(), |(_, part)| part);
        match (0..out.len()).find(|i| out[*i].is_empty() && (c.parts[*i].c == name || c.parts[*i].c == own.name)) {
            Some(i) => out[i].clone_from(&own.strokes),
            None => left.extend(&own.strokes),
        }
    }
    let empty: Vec<usize> = (0..out.len()).filter(|i| out[*i].is_empty()).collect();
    match (empty.as_slice(), left.is_empty()) {
        ([], true) => {}
        ([one], false) => out[*one] = left,
        _ => return None,
    }
    Some(out)
}
