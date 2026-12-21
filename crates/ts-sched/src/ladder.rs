//! How well one word is known, as a rung that moves one step at a time.

use serde::{Deserialize, Serialize};

/// What the learner has shown they can do with a word, lowest first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rung {
    /// Has met the word.
    #[default]
    Seen,
    /// Picks the meaning or the word from choices.
    Recognised,
    /// Remembers the meaning or reading without choices.
    Recalled,
    /// Uses the word in speech or writing of their own.
    Produced,
}

impl Rung {
    fn up(self) -> Rung {
        match self {
            Rung::Seen => Rung::Recognised,
            Rung::Recognised => Rung::Recalled,
            Rung::Recalled | Rung::Produced => Rung::Produced,
        }
    }

    fn down(self) -> Rung {
        match self {
            Rung::Seen | Rung::Recognised => Rung::Seen,
            Rung::Recalled => Rung::Recognised,
            Rung::Produced => Rung::Recalled,
        }
    }
}

/// One observation. The boolean says whether the answer was right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Evidence {
    /// The word was shown, with nothing to answer.
    Seen,
    Recognise(bool),
    Recall(bool),
    Produce(bool),
    /// The tone was asked for. Affects only the tone side rung.
    Tone(bool),
    /// The character was written by hand. Affects only the writing side rung.
    Write(bool),
}

/// What [`Ladder::apply`] changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Change {
    /// Nothing changed.
    Same,
    /// Moved up to this rung.
    Up(Rung),
    /// Moved down to this rung.
    Down(Rung),
    /// The tone side rung was gained (true) or lost (false).
    Tone(bool),
    /// The writing side rung was gained (true) or lost (false).
    Writing(bool),
}

/// The record for one word. A new record is at [`Rung::Seen`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ladder {
    pub rung: Rung,
    /// The last tone answer was right.
    pub tone: bool,
    /// The last handwriting answer was right.
    pub writing: bool,
}

impl Ladder {
    /// Updates the record with one observation.
    ///
    /// A right answer to a harder task than the current rung moves the word up one
    /// rung, never two, because one right answer can be luck. A wrong answer moves
    /// it down one rung when the task belongs to the current rung or a lower one.
    /// A wrong answer to a harder task changes nothing, because the record never
    /// said the learner could do that task.
    pub fn apply(&mut self, e: Evidence) -> Change {
        match e {
            Evidence::Seen => Change::Same,
            Evidence::Recognise(right) => self.main(Rung::Recognised, right),
            Evidence::Recall(right) => self.main(Rung::Recalled, right),
            Evidence::Produce(right) => self.main(Rung::Produced, right),
            Evidence::Tone(right) if right != self.tone => {
                self.tone = right;
                Change::Tone(right)
            }
            Evidence::Write(right) if right != self.writing => {
                self.writing = right;
                Change::Writing(right)
            }
            Evidence::Tone(_) | Evidence::Write(_) => Change::Same,
        }
    }

    fn main(&mut self, tested: Rung, right: bool) -> Change {
        if right && tested > self.rung {
            self.rung = self.rung.up();
            Change::Up(self.rung)
        } else if !right && tested <= self.rung {
            self.rung = self.rung.down();
            Change::Down(self.rung)
        } else {
            Change::Same
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn ladder_moves_at_most_one_rung() {
        let rung = match kani::any::<u8>() % 4 {
            0 => Rung::Seen,
            1 => Rung::Recognised,
            2 => Rung::Recalled,
            _ => Rung::Produced,
        };
        let mut ladder = Ladder { rung, tone: kani::any(), writing: kani::any() };
        let right = kani::any();
        let evidence = match kani::any::<u8>() % 6 {
            0 => Evidence::Seen,
            1 => Evidence::Recognise(right),
            2 => Evidence::Recall(right),
            3 => Evidence::Produce(right),
            4 => Evidence::Tone(right),
            _ => Evidence::Write(right),
        };
        let before = ladder.rung;
        ladder.apply(evidence);
        let step = ladder.rung as i32 - before as i32;
        assert!((-1..=1).contains(&step));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Evidence::*;

    const RUNGS: [Rung; 4] = [Rung::Seen, Rung::Recognised, Rung::Recalled, Rung::Produced];

    fn at(rung: Rung) -> Ladder {
        Ladder { rung, ..Ladder::default() }
    }

    #[test]
    fn right_recall_climbs_one_rung_at_a_time() {
        let mut w = Ladder::default();
        assert_eq!(w.apply(Recall(true)), Change::Up(Rung::Recognised));
        assert_eq!(w.apply(Recall(true)), Change::Up(Rung::Recalled));
        assert_eq!(w.apply(Recall(true)), Change::Same);
        assert_eq!(w.apply(Recognise(true)), Change::Same);
        assert_eq!(w.apply(Produce(true)), Change::Up(Rung::Produced));
        assert_eq!(w.apply(Produce(true)), Change::Same);
    }

    #[test]
    fn recognising_alone_never_reaches_recalled() {
        let mut w = Ladder::default();
        for _ in 0..10 {
            w.apply(Recognise(true));
        }
        assert_eq!(w.rung, Rung::Recognised);
    }

    #[test]
    fn failed_recall_moves_down_at_most_one_rung() {
        let after = RUNGS.map(|rung| {
            let mut w = at(rung);
            w.apply(Recall(false));
            w.rung
        });
        assert_eq!(after, [Rung::Seen, Rung::Recognised, Rung::Recognised, Rung::Recalled]);
    }

    #[test]
    fn every_observation_moves_at_most_one_rung_in_the_right_direction() {
        for rung in RUNGS {
            for right in [true, false] {
                for e in [Recognise(right), Recall(right), Produce(right)] {
                    let mut w = at(rung);
                    let change = w.apply(e);
                    let step = w.rung as i32 - rung as i32;
                    match change {
                        Change::Same => assert_eq!(step, 0),
                        Change::Up(to) => assert_eq!((step, to, right), (1, w.rung, true)),
                        Change::Down(to) => assert_eq!((step, to, right), (-1, w.rung, false)),
                        other => panic!("{other:?}"),
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_falls_below_seen() {
        let mut w = at(Rung::Produced);
        for _ in 0..10 {
            w.apply(Recognise(false));
        }
        assert_eq!(w.rung, Rung::Seen);
        assert_eq!(w.apply(Recognise(false)), Change::Same);
        assert_eq!(w.apply(Seen), Change::Same);
    }

    #[test]
    fn side_rungs_do_not_move_the_main_rung() {
        let mut w = at(Rung::Recalled);
        assert_eq!(w.apply(Tone(true)), Change::Tone(true));
        assert_eq!(w.apply(Tone(true)), Change::Same);
        assert_eq!(w.apply(Write(true)), Change::Writing(true));
        assert_eq!(w.apply(Tone(false)), Change::Tone(false));
        assert_eq!(w, Ladder { rung: Rung::Recalled, tone: false, writing: true });
    }

    #[test]
    fn saved_form_is_stable() {
        let w = Ladder { rung: Rung::Recalled, tone: true, writing: false };
        let text = serde_json::to_string(&w).unwrap();
        assert_eq!(text, r#"{"rung":"recalled","tone":true,"writing":false}"#);
        assert_eq!(serde_json::from_str::<Ladder>(&text).unwrap(), w);
        assert_eq!(serde_json::from_str::<Ladder>("{}").unwrap(), Ladder::default());
    }
}
