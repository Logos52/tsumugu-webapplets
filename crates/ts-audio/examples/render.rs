//! Writes sample WAV files so that a person can listen to the voices and the game sounds.
//!
//! `cargo run -p ts-audio --example render -- <folder>`

use std::path::PathBuf;
use ts_audio::{
    sfx::{self, Sfx},
    synth, wav,
};

const RATE: f32 = 48_000.0;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        return Err("give the folder to write to".into());
    };
    std::fs::create_dir_all(&dir)?;
    let save = |name: String, s: Vec<f32>| std::fs::write(dir.join(name), wav::encode(&s, RATE as u32));

    // Words with the tones as spoken: 你好 is 2 3.
    let words: [(&str, &[(&str, u8)]); 12] = [
        ("ni-hao", &[("ni", 2), ("hao", 3)]),
        ("xie-xie", &[("xie", 4), ("xie", 5)]),
        ("lao-shi", &[("lao", 3), ("shi", 1)]),
        ("zhuo-zi", &[("zhuo", 1), ("zi", 5)]),
        ("xue-xiao", &[("xue", 2), ("xiao", 4)]),
        ("peng-you", &[("peng", 2), ("you", 5)]),
        ("tai-wan", &[("tai", 2), ("wan", 1)]),
        ("jie-jie", &[("jie", 3), ("jie", 5)]),
        ("lü-you", &[("lü", 3), ("you", 2)]),
        ("er-duo", &[("er", 3), ("duo", 1)]),
        ("ri-ben", &[("ri", 4), ("ben", 3)]),
        ("cheng-zhi", &[("cheng", 2), ("zhi", 1)]),
    ];
    for v in synth::voices() {
        for t in 1..=4 {
            save(format!("{}-ma{t}.wav", v.id), synth::say(&[("ma", t)], &v, RATE))?;
        }
        for (name, w) in &words {
            save(format!("{}-{name}.wav", v.id), synth::say(w, &v, RATE))?;
        }
    }
    let middle = synth::voices()[1];
    for s in synth::SYLLABLES.split_whitespace() {
        save(format!("syllable-{s}.wav"), synth::say(&[(s, 1)], &middle, RATE))?;
    }

    let sounds = [
        ("tap", Sfx::Tap),
        ("pick", Sfx::Pick),
        ("drop", Sfx::Drop),
        ("right", Sfx::Right),
        ("wrong", Sfx::Wrong),
        ("combo1", Sfx::Combo(1)),
        ("combo5", Sfx::Combo(5)),
        ("combo10", Sfx::Combo(10)),
        ("level", Sfx::Level),
        ("finish", Sfx::Finish),
        ("tick", Sfx::Tick),
        ("whoosh", Sfx::Whoosh),
    ];
    for (name, s) in sounds {
        save(format!("sfx-{name}.wav"), sfx::render(s, RATE))?;
    }
    Ok(())
}
