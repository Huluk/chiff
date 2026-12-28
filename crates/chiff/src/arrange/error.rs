//! Why nothing is written for a track or a tune.

use std::fmt;

/// Why no hand, chords or key can be found for a track; `at` is a place among
/// its events.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandError {
    /// The hand is not written for the instrument, or it is no guitar for
    /// [`fingerstyle()`](crate::arrange::fingerstyle()).
    Instrument,
    /// The track is neither a melody nor a harmony, or has no lead where one is
    /// needed.
    Style,
    /// A note is of the lower hand already.
    LowerHand { at: usize },
    /// A hit, or a note or a chord whose times are refused.
    Event { at: usize },
    /// The bars are not as [`Bars`](crate::arrange::Bars) says, or too long to
    /// find chords or a key in: more than 100 000 quarter notes.
    Bars,
}

impl HandError {
    /// The event it names.
    pub fn event(self) -> Option<usize> {
        match self {
            HandError::LowerHand { at } | HandError::Event { at } => Some(at),
            _ => None,
        }
    }
}

impl fmt::Display for HandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HandError::Instrument => f.write_str("not a hand of this instrument"),
            HandError::Style => f.write_str("neither a melody nor a harmony with a lead"),
            HandError::LowerHand { at } => write!(f, "event {at} is of the lower hand already"),
            HandError::Event { at } => {
                write!(f, "event {at} is a hit, starts before 0 or has no length")
            }
            HandError::Bars => f.write_str("bars out of order, too long or of no beats"),
        }
    }
}

impl std::error::Error for HandError {}

/// Why a [`Tune`](crate::arrange::Tune) is refused; `at` is a place in the list named.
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
    /// Of more than 7 sharps or flats.
    Signature { signature: i8 },
    /// Further from tick 0 than the longest tune.
    Downbeat { downbeat: i64 },
    /// Before tick 0 or the change before it, or past the longest tune.
    MetreChange { at: usize },
    /// One that starts before tick 0, has a length below 0 or goes past the
    /// longest tune.
    Caesura { at: usize },
    /// Strums from a tick further from tick 0 than the longest tune.
    From { from: i64 },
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
            TuneError::Signature { signature } => {
                write!(f, "signature {signature} is not from -7 to 7")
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
            TuneError::From { from } => write!(f, "strums from {from} are too far from the start"),
        }
    }
}

impl std::error::Error for TuneError {}
