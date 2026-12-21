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
    /// compass ([`crate::Organ::COMPASS`]); on the voice, of a key outside
    /// the singer's compass ([`crate::Singer::compass`]).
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
    /// A vibrato share not in 0..=1 (NaN included): a flute's, of the
    /// one recorded, or a voice's, of its singer's depth.
    InvalidVibrato { vibrato: f64 },
    /// A voice's singer with `field` outside the box the voice is tested
    /// over (see [`crate::Singer`]).
    ///
    /// **Unstable**: the voice is still being tuned, and its interface will
    /// grow (more of what sets singers apart). Its options and its sound may
    /// change in any release; [`crate::revision`] of
    /// [`crate::InstrumentKind::Voice`] rises with its sound.
    InvalidSinger { field: &'static str },
    /// A vowel's formants outside 50 Hz to 10 kHz, or not rising as its
    /// singer sings them: the pair of singer and vowel is refused, not the
    /// singer, who sings other vowels (see [`crate::VowelFormants`] and
    /// [`crate::Singer::f2_scale`]); `at`: the step of a run whose vowel
    /// it is, `None` for the voice's own vowel, within a run too. The order of F1, F2 and F3 is
    /// judged after the singer's formant and F2 scales, so what is refused
    /// depends on the singer; and before F1 is raised to follow a high note,
    /// so a vowel let through can still end with F1 above F2 on high notes
    /// (as a woman's classical U and O at F2 scale 0.7 from about C5).
    ///
    /// **Unstable**: the voice is still being tuned, and its interface will
    /// grow (more of what sets singers apart). Its options and its sound may
    /// change in any release; [`crate::revision`] of
    /// [`crate::InstrumentKind::Voice`] rises with its sound.
    InvalidVowel { at: Option<usize> },
    /// A voice's [`crate::Voice::approach_for`] below 0; `approach` is the
    /// length given.
    ///
    /// **Unstable**: the voice is still being tuned, and its interface will
    /// grow (more of what sets singers apart). Its options and its sound may
    /// change in any release; [`crate::revision`] of
    /// [`crate::InstrumentKind::Voice`] rises with its sound.
    InvalidApproach { approach: Micros },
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
                write!(f, "vibrato {vibrato} not in 0..=1")
            }
            Error::InvalidSinger { field } => write!(f, "singer's {field} outside its range"),
            Error::InvalidVowel { at } => write!(f, "invalid vowel formants{}", At(*at)),
            Error::InvalidApproach { approach } => {
                write!(f, "approach sized for {} µs, below 0", approach.0)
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
            (
                Error::InvalidSinger { field: "breath" },
                "singer's breath outside its range",
            ),
            (
                Error::InvalidApproach {
                    approach: Micros(-1),
                },
                "approach sized for -1 µs, below 0",
            ),
        ];
        for (error, text) in cases {
            assert_eq!(error.to_string(), text);
        }
    }
}
