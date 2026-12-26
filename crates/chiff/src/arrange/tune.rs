//! A tune as a score writes it, before it has a tempo or an instrument.

use std::fmt;

use crate::arrange::metre::{Grid, Metre};

/// A tune as a score writes it, one note at a time, for
/// [`chords()`](crate::arrange::chords()) and [`downbeat()`](crate::arrange::downbeat()). Its times
/// are ticks from its start.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tune {
    /// In order, none starting before the end of the one before it.
    pub notes: Vec<TuneNote>,
    /// Ticks of a quarter note: a multiple of 4, at most 2^20.
    pub quarter: i64,
    /// Where the tune ends, with any rest after its last note, whose end it is
    /// if not given.
    pub end: Option<i64>,
    pub metre: Metre,
    /// A bar line: 0, or the first after an upbeat, as
    /// [`downbeat()`](crate::arrange::downbeat()) guesses it.
    pub downbeat: i64,
    /// Where the metre changes, in order. Bars as long go on, others start anew
    /// there.
    pub metre_changes: Vec<(i64, Metre)>,
    /// Silences outside the bars, as between two verses: where each starts and
    /// how long it is.
    pub caesuras: Vec<(i64, i64)>,
    /// Set for chant, which has no bars: nothing of them is read then.
    pub chant: Option<Chant>,
}

impl Tune {
    /// A tune in 4/4 from tick 0 on.
    pub fn new(notes: Vec<TuneNote>, quarter: i64) -> Tune {
        Tune {
            notes,
            quarter,
            end: None,
            metre: Metre::default(),
            downbeat: 0,
            metre_changes: Vec::new(),
            caesuras: Vec::new(),
            chant: None,
        }
    }

    pub fn end(self, end: i64) -> Tune {
        Tune {
            end: Some(end),
            ..self
        }
    }

    pub fn metre(self, metre: Metre) -> Tune {
        Tune { metre, ..self }
    }

    pub fn downbeat(self, downbeat: i64) -> Tune {
        Tune { downbeat, ..self }
    }

    pub fn metre_changes(self, metre_changes: Vec<(i64, Metre)>) -> Tune {
        Tune {
            metre_changes,
            ..self
        }
    }

    pub fn caesuras(self, caesuras: Vec<(i64, i64)>) -> Tune {
        Tune { caesuras, ..self }
    }

    pub fn chant(self, chant: Chant) -> Tune {
        Tune {
            chant: Some(chant),
            ..self
        }
    }

    /// Its bars with a bar line at `downbeat`.
    pub(crate) fn grid(&self, downbeat: i64) -> Grid {
        Grid::new(
            self.quarter,
            self.metre,
            downbeat,
            &self.metre_changes,
            &self.caesuras,
        )
    }

    pub(crate) fn check(&self) -> Result<(), TuneError> {
        let quarter = self.quarter;
        if !(4..=1 << 20).contains(&quarter) || quarter % 4 != 0 {
            return Err(TuneError::Quarter { quarter });
        }
        let longest = LONGEST * quarter;
        let time = |tick: i64| (0..=longest).contains(&tick);
        let mut before = 0;
        for (at, note) in self.notes.iter().enumerate() {
            let follows = note.start >= before && time(note.start) && time(note.length);
            before = note.start.saturating_add(note.length);
            if !follows || !time(before) {
                return Err(TuneError::Note { at });
            }
        }
        if let Some(end) = self.end.filter(|&end| end < before || !time(end)) {
            return Err(TuneError::End { end });
        }
        if self.chant.is_some() {
            return Ok(());
        }
        let downbeat = self.downbeat;
        if !(-longest..=longest).contains(&downbeat) {
            return Err(TuneError::Downbeat { downbeat });
        }
        let mut before = 0;
        for (at, &(tick, _)) in self.metre_changes.iter().enumerate() {
            if tick < before || !time(tick) {
                return Err(TuneError::MetreChange { at });
            }
            before = tick;
        }
        let refused = |c: &(i64, i64)| !time(c.0) || !time(c.1);
        match self.caesuras.iter().position(refused) {
            Some(at) => Err(TuneError::Caesura { at }),
            None => Ok(()),
        }
    }
}

/// Why a [`Tune`] is refused; `at` is a place in the list named.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TuneError {
    /// Not a multiple of 4 from 4 to 2^20.
    Quarter { quarter: i64 },
    /// A note before tick 0, before the end of the one before it, of a length
    /// below 0 or past the longest tune, 100 000 quarter notes.
    Note { at: usize },
    /// Before the end of the last note, or past the longest tune.
    End { end: i64 },
    /// Further from tick 0 than the longest tune.
    Downbeat { downbeat: i64 },
    /// Before tick 0 or the change before it, or past the longest tune.
    MetreChange { at: usize },
    /// One that starts before tick 0, has a length below 0 or goes past the
    /// longest tune.
    Caesura { at: usize },
}

impl fmt::Display for TuneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TuneError::Quarter { quarter } => {
                write!(f, "quarter {quarter} is not a multiple of 4 from 4 to 2^20")
            }
            TuneError::Note { at } => write!(
                f,
                "note {at} starts before the end of the one before it, or has no place in a tune"
            ),
            TuneError::End { end } => {
                write!(f, "end {end} is before the last note's, or too late")
            }
            TuneError::Downbeat { downbeat } => {
                write!(f, "downbeat {downbeat} is too far from the start")
            }
            TuneError::MetreChange { at } => {
                write!(
                    f,
                    "metre change {at} is before the one before it, or has no place in a tune"
                )
            }
            TuneError::Caesura { at } => write!(f, "caesura {at} has no place in a tune"),
        }
    }
}

impl std::error::Error for TuneError {}

/// The longest tune, in quarter notes: hours of music.
const LONGEST: i64 = 100_000;

/// A note of a [`Tune`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TuneNote {
    /// As a MIDI note.
    pub key: u8,
    pub start: i64,
    pub length: i64,
    /// Whether a phrase ends with it; the last note of a tune ends one anyway.
    pub phrase_end: bool,
}

impl TuneNote {
    pub fn new(key: u8, start: i64, length: i64) -> TuneNote {
        TuneNote {
            key,
            start,
            length,
            phrase_end: false,
        }
    }

    /// The same note at the end of a phrase.
    pub fn phrase_end(self) -> TuneNote {
        TuneNote {
            phrase_end: true,
            ..self
        }
    }

    pub(crate) fn end(&self) -> i64 {
        self.start + self.length
    }
}

/// What is known of a chant.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chant {
    /// Where its neumes start, in any order; a chord changes nowhere else. Not
    /// given, it may at any note.
    pub neumes: Option<Vec<i64>>,
}

impl Chant {
    pub fn neumes(self, neumes: Vec<i64>) -> Chant {
        Chant {
            neumes: Some(neumes),
        }
    }
}
