use core::fmt;

use crate::instrument::{Capability, InstrumentKind};
use crate::time::Micros;

/// Why a sound was not rendered or a track not taken. `at`: the note
/// of a chord at fault, `None` for a single note; in a track, the event at
/// fault (its place in `Track::events`).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// Outside 8 000..=192 000 Hz; within it, from `Timeline::add`, the
    /// part's, not the timeline's.
    InvalidSampleRate(u32),
    /// Not finite, below 1 Hz, or not below the highest pitch the
    /// instrument renders at the sample rate (see [`crate::Instrument`];
    /// at most half the sample rate).
    InvalidPitch { hz: f64, at: Option<usize> },
    /// At most 0, or a note or chord above 60 s.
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
    /// [`crate::Singer::f2_scale`]); `at`: the event of a track whose vowel
    /// it is, `None` for the voice's own vowel. The order of F1, F2 and F3 is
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
    /// of them 0. In a track, at the event, whichever of these it is.
    InvalidSpread { at: Option<usize> },
    /// A registration of no stops, on the organ or the harpsichord.
    InvalidRegistration,
    /// An emphasis not in −1..=1 (NaN included): of a chord's note at `at`;
    /// `None`: of a single note, or a chord's not one per note. In a track,
    /// at the event, whichever of these it is.
    InvalidEmphasis { at: Option<usize> },
    /// Data the sound needs was not given to the renderer.
    MissingData(DataSet),
    /// The instrument cannot do this, or this build does not render it yet.
    Unsupported {
        instrument: InstrumentKind,
        what: Capability,
    },
    /// A4 outside 220 to 880 Hz, a range that holds historical pitches.
    InvalidA4(f64),
    /// A key above 127, of a note (`None`) or of the event at `at`
    /// ([`crate::Note::key`]); one the tuning table's keyboard map leaves
    /// out, or one it tunes to no finite Hz above 0; `None` from
    /// `TuningTable` itself.
    InvalidKey { key: u8, at: Option<usize> },
    /// A tuning table that cannot tune: a Scala text it cannot read, at
    /// its `line` (from 1), or an offset of `TuningTable::twelve` not
    /// finite, at its place (1 for C); `what` says what is wrong, for
    /// people.
    InvalidTuning { line: usize, what: &'static str },
    /// An event starting before 0; from `Timeline::add`, a part, `at` the
    /// parts before it.
    InvalidStart { start: Micros, at: usize },
    /// A gain not finite or above 48 dB: of the event at `at`, `None`
    /// for the track's own; from `Timeline::add`, of a part, `at` the
    /// parts before it.
    InvalidGain { gain_db: f64, at: Option<usize> },
    /// A metric weight outside 0 to 1.
    InvalidWeight { weight: f64, at: usize },
    /// An event the track's style does not take: more than one event
    /// in [`crate::Style::Single`]; a chord in a melody, or a note of a
    /// melody that starts before the one before it ends; a hit in any
    /// style but [`crate::Style::Hits`], or anything else in that one.
    InvalidEvent { at: usize },
    /// Notes of a harmony that one player cannot hold at once: on the cello more
    /// than two, or two that the hand does not reach on neighbouring strings, those
    /// held on staying on theirs. `keys` are their written keys, the lowest first,
    /// `at` the event that starts last. Play them with two tracks, each a cello.
    UnreachableChord { keys: Vec<u8>, at: usize },
    /// A track's tempo factor not finite or not above 0, in a style that
    /// uses it ([`crate::Style::Harmony`]).
    InvalidTempoFactor { tempo_factor: f64 },
    /// From `Part::audio`: the sample at `at` is NaN or an infinity.
    InvalidAudio { at: usize },
    /// From `Timeline::add`: a part's pan not in −1..=1 (NaN included), `at`
    /// the parts before it.
    InvalidPan { pan: f64, at: usize },
    /// From `Timeline::stereo`: a level not in 0 to 48 dB (NaN included), or
    /// a delay not in 0 to 10 ms.
    InvalidStereo { level_db: f64, delay: Micros },
    /// From `Timeline::room`: an amount not in 0 to 1 (NaN included).
    InvalidRoom { amount: f64 },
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
            Error::InvalidSampleRate(rate) if (8_000..=192_000).contains(rate) => {
                write!(f, "sample rate {rate} Hz does not match")
            }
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
            Error::InvalidSpread { at: Some(at) } => write!(f, "invalid spread at {at}"),
            Error::InvalidSpread { at: None } => {
                write!(f, "offsets not one per note, or none of them 0")
            }
            Error::InvalidRegistration => write!(f, "registration of no stops"),
            Error::InvalidEmphasis { at } => {
                write!(f, "emphasis not in -1..=1, or not one per note{}", At(*at))
            }
            Error::MissingData(DataSet::Organ) => {
                write!(f, "missing data: the organ's stops (chiff-organ)")
            }
            Error::Unsupported { instrument, what } => {
                write!(f, "{what:?} not supported on {instrument:?}")
            }
            Error::InvalidA4(hz) => write!(f, "invalid A4 {hz} Hz"),
            Error::InvalidKey { key, at } => {
                write!(f, "key {key} outside 0..=127 or not tuned{}", At(*at))
            }
            Error::InvalidTuning { line, what } => match what.split_once(':') {
                Some(("scl" | "kbm", _)) => write!(f, "{what} at line {line}"),
                _ => write!(f, "{what} at place {line}"),
            },
            Error::InvalidStart { start, at } => {
                write!(f, "start {} µs before 0 at {at}", start.0)
            }
            Error::InvalidGain { gain_db, at } => {
                write!(f, "invalid gain {gain_db} dB{}", At(*at))
            }
            Error::InvalidWeight { weight, at } => {
                write!(f, "weight {weight} not in 0..=1 at {at}")
            }
            Error::InvalidEvent { at } => write!(f, "event at {at} not taken by the style"),
            Error::UnreachableChord { keys, at } => {
                write!(f, "one player cannot hold ")?;
                for (i, &key) in keys.iter().enumerate() {
                    let and = if i == 0 { "" } else { " and " };
                    write!(f, "{and}{}", Name(key))?;
                }
                write!(f, " at once at {at}")
            }
            Error::InvalidTempoFactor { tempo_factor } => {
                write!(f, "invalid tempo factor {tempo_factor}")
            }
            Error::InvalidAudio { at } => write!(f, "audio not finite at {at}"),
            Error::InvalidPan { pan, at } => write!(f, "pan {pan} not in -1..=1 at {at}"),
            Error::InvalidStereo { level_db, delay } => write!(
                f,
                "stereo by {level_db} dB and {} µs, not in 0..=48 dB and 0..=10000 µs",
                delay.0
            ),
            Error::InvalidRoom { amount } => {
                write!(f, "amount {amount} of a room not in 0..=1")
            }
        }
    }
}

impl std::error::Error for Error {}

/// A key by its name: 60 is C4.
struct Name(u8);

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const NAMES: [&str; 12] = [
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
        ];
        let (name, octave) = (NAMES[usize::from(self.0 % 12)], i32::from(self.0 / 12) - 1);
        write!(f, "{name}{octave}")
    }
}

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
                Error::InvalidSampleRate(44_100),
                "sample rate 44100 Hz does not match",
            ),
            (Error::InvalidSpread { at: Some(0) }, "invalid spread at 0"),
            (
                Error::UnreachableChord {
                    keys: vec![36, 40, 66],
                    at: 2,
                },
                "one player cannot hold C2 and E2 and F#4 at once at 2",
            ),
            (
                Error::InvalidEmphasis { at: Some(1) },
                "emphasis not in -1..=1, or not one per note at 1",
            ),
            (
                Error::InvalidTuning {
                    line: 3,
                    what: "offset not finite",
                },
                "offset not finite at place 3",
            ),
            (
                Error::InvalidTuning {
                    line: 3,
                    what: "scl: not a pitch",
                },
                "scl: not a pitch at line 3",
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
