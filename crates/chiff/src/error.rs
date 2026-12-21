use core::fmt;

use crate::instrument::{Capability, InstrumentKind};
use crate::time::Micros;

/// Why a sound was not rendered. `at`: the step of a run or the note of a
/// chord at fault, `None` for a single note.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// Outside 8 000..=192 000 Hz.
    InvalidSampleRate(u32),
    /// Not finite, below 1 Hz, or not below the highest pitch the
    /// instrument renders at the sample rate (see [`crate::Instrument`];
    /// at most half the sample rate); on the organ, of a key outside its
    /// compass ([`crate::Organ::COMPASS`]).
    InvalidPitch { hz: f64, at: Option<usize> },
    /// At most 0, a note or chord above 20 s, a run above 60 s in all.
    InvalidLength { length: Micros, at: Option<usize> },
    /// A tongued attack fraction not in (0, 1].
    InvalidOnset {
        attack_fraction: f64,
        at: Option<usize>,
    },
    /// An accent on a note the chord does not have.
    AccentOutOfRange { index: usize, notes: usize },
    /// An accent's boost that is not finite, or above 48 dB.
    InvalidBoost { boost_db: f64 },
    /// A flute's vibrato, a share of the one recorded, not in 0..=1
    /// (NaN included).
    InvalidVibrato { vibrato: f64 },
    /// At the first note, in the order of the chord's pitches as given,
    /// whose offset is negative or at or after the chord's length: of
    /// `Spread::Offsets`, or of the roll `Spread::Natural` plays (a chord
    /// too short for its roll); `None`: offsets not one per note, or none
    /// of them 0.
    InvalidSpread { at: Option<usize> },
    /// An organ registration of no stops.
    InvalidRegistration,
    /// Data the sound needs was not given to the renderer.
    MissingData(DataSet),
    /// The instrument cannot do this, or this build does not render it yet.
    Unsupported {
        instrument: InstrumentKind,
        what: Capability,
    },
}

/// A set of measured data from a data package.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataSet {
    /// The organ's stops, from `chiff-organ`.
    Organ,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidSampleRate(rate) => {
                write!(f, "sample rate {rate} Hz outside 8000..=192000")
            }
            Error::InvalidPitch { hz, at } => write!(f, "invalid pitch {hz} Hz{}", At(*at)),
            Error::InvalidLength { length, at } => {
                write!(f, "invalid length {} µs{}", length.0, At(*at))
            }
            Error::InvalidOnset {
                attack_fraction,
                at,
            } => write!(
                f,
                "attack fraction {attack_fraction} not in (0, 1]{}",
                At(*at)
            ),
            Error::AccentOutOfRange { index, notes } => {
                write!(f, "accent on note {index} of a chord of {notes}")
            }
            Error::InvalidBoost { boost_db } => write!(f, "invalid accent boost {boost_db} dB"),
            Error::InvalidVibrato { vibrato } => {
                write!(f, "flute vibrato {vibrato} not in 0..=1")
            }
            Error::InvalidSpread { at: Some(at) } => {
                write!(f, "offset at {at} negative or not before the end")
            }
            Error::InvalidSpread { at: None } => {
                write!(f, "offsets not one per note, or none of them 0")
            }
            Error::InvalidRegistration => write!(f, "organ registration of no stops"),
            Error::MissingData(DataSet::Organ) => {
                write!(f, "missing data: the organ's stops (chiff-organ)")
            }
            Error::Unsupported { instrument, what } => {
                write!(f, "{what:?} not supported on {instrument:?}")
            }
        }
    }
}

impl std::error::Error for Error {}

struct At(Option<usize>);

impl fmt::Display for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(at) => write!(f, " at {at}"),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_wrong() {
        let cases = [
            (
                Error::InvalidSampleRate(7),
                "sample rate 7 Hz outside 8000..=192000",
            ),
            (
                Error::InvalidPitch { hz: -1.0, at: None },
                "invalid pitch -1 Hz",
            ),
            (
                Error::InvalidLength {
                    length: Micros(0),
                    at: Some(2),
                },
                "invalid length 0 µs at 2",
            ),
            (
                Error::Unsupported {
                    instrument: InstrumentKind::Harp,
                    what: Capability::Note,
                },
                "Note not supported on Harp",
            ),
        ];
        for (error, text) in cases {
            assert_eq!(error.to_string(), text);
        }
    }
}
