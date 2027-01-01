const ENDS: &str = "。！？!?.．｡\n";
const CLOSES: &str = "」』”’\"')）";

pub fn sentences(text: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut ended = false;
    for c in text.chars() {
        let ends = ENDS.contains(c);
        if ended && !ends && !CLOSES.contains(c) && !c.is_whitespace() {
            all.push(String::new());
            ended = false;
        }
        if let Some(s) = all.last_mut() {
            s.push(if c == '\n' { ' ' } else { c });
        }
        ended |= ends;
    }
    all.iter().map(|s| s.trim().to_string()).filter(|s| s.chars().any(char::is_alphanumeric)).collect()
}

pub fn joined(parts: &[String]) -> String {
    let mut out = String::new();
    for s in parts {
        if out.ends_with(|c: char| c.is_ascii()) {
            out.push(' ');
        }
        out.push_str(s);
    }
    out
}

pub const ENOUGH: u32 = 100;

pub fn closest(shares: &[u32]) -> Option<usize> {
    let most = shares.iter().max().filter(|n| **n >= ENOUGH)?;
    shares.iter().position(|n| n == most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_after_each_sentence() {
        assert_eq!(sentences("有一隻貓。貓在椅子上面！！桌子呢？"), ["有一隻貓。", "貓在椅子上面！！", "桌子呢？"]);
        assert_eq!(sentences("他說：「你好。」我走了"), ["他說：「你好。」", "我走了"]);
        assert_eq!(sentences("yǒu yì zhī māo. māo zài yǐzi shàngmiàn"), ["yǒu yì zhī māo.", "māo zài yǐzi shàngmiàn"]);
        assert_eq!(sentences("桌子\n\n椅子\n"), ["桌子", "椅子"]);
        assert_eq!(sentences(" 。。 "), Vec::<String>::new());
    }

    #[test]
    fn sentences_come_together_again() {
        assert_eq!(joined(&["有貓。".into(), "有狗。".into()]), "有貓。有狗。");
        assert_eq!(joined(&["yǒu māo.".into(), "yǒu gǒu.".into()]), "yǒu māo. yǒu gǒu.");
    }

    #[test]
    fn the_first_of_the_closest_wins() {
        assert_eq!(closest(&[101, 203, 203]), Some(1));
        assert_eq!(closest(&[99, 3]), None);
        assert_eq!(closest(&[]), None);
    }
}
