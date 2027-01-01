use std::io::{BufRead, stdin};
use ts_grammar::Checker;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pack = std::env::args().nth(1).ok_or("the path of checker.json")?;
    let pack = serde_json::from_str(&std::fs::read_to_string(pack)?)?;
    let checker = Checker::new(&pack)?;
    for line in stdin().lock().lines() {
        let line = line?;
        let chars: Vec<char> = line.chars().collect();
        let marks: Vec<String> = checker
            .check(&line)
            .into_iter()
            .map(|m| format!("{}|{}|{}", m.rule, chars[m.start..m.end].iter().collect::<String>(), m.why))
            .collect();
        println!("{}\t{}\t{}", checker.cut(&line).join(" "), line, marks.join("\t"));
    }
    Ok(())
}
