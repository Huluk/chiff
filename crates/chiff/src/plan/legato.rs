//! Notes one after another that one clip holds, as each hangs on the one before: a
//! legato line of the voice, a passage of the cello, notes slurred on a string of the
//! guitar. The planner makes them; a caller writes a [`crate::Track`].

use crate::instrument::cello::passage::Passage;
use crate::instrument::{Instrument, PalmMute, Phone};
use crate::sound::Join;
use crate::time::Micros;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Legato {
    pub(crate) instrument: Instrument,
    pub(crate) steps: Vec<Step>,
    pub(crate) seed: u64,
    pub(crate) kind: LegatoKind,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LegatoKind {
    /// Of the voice, faded out over `release` at its end.
    Sung { release: Micros },
    /// Of the cello, a part of a melody.
    Bowed(Passage),
    /// On a string of the guitar, as loud as its first note alone, with the
    /// emphasis of each note, under `palm`.
    Slurred { emphases: Vec<f64>, palm: PalmMute },
}

impl Legato {
    /// All its steps together.
    pub(crate) fn length(&self) -> Micros {
        Micros(self.steps.iter().fold(0, |total: i64, step| {
            total.saturating_add(match step {
                Step::Note(note) => note.length.0,
                Step::Rest(length) => length.0,
            })
        }))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    Note(StepNote),
    Rest(Micros),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StepNote {
    pub(crate) hz: f64,
    pub(crate) length: Micros,
    pub(crate) join: Join,
    /// A voice's phone on this note, a vowel gliding there from the one before as
    /// the pitch does; `None`: the voice's own.
    pub(crate) phone: Option<Phone>,
}
