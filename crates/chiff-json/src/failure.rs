//! Why a call of an interface failed: its code, message and place.

use std::fmt;

use chiff::Error;

use crate::request::ReadError;
use crate::request::arrange::HandFailure;
use crate::request::track::SessionError;

macro_rules! codes {
    ($($(#[$doc:meta])* $name:ident = $value:literal,)*) => {
        $($(#[$doc])* pub const $name: i32 = $value;)*
        /// Every code with its name.
        pub const CODES: &[(&str, i32)] = &[$((stringify!($name), $name)),*];
    };
}

codes! {
    CHIFF_OK = 0,
    /// `json` or `out` is null.
    CHIFF_ERROR_NULL_ARGUMENT = 1,
    /// `data` is neither null nor `chiff_organ_data()`.
    CHIFF_ERROR_INVALID_DATA = 2,
    CHIFF_ERROR_INVALID_UTF8 = 3,
    /// Not JSON, or not a request of the shape doc/dev/json.md gives.
    CHIFF_ERROR_BAD_JSON = 4,
    /// chiff panicked: a bug.
    CHIFF_ERROR_PANIC = 5,
    CHIFF_ERROR_INVALID_SAMPLE_RATE = 6,
    CHIFF_ERROR_INVALID_PITCH = 7,
    CHIFF_ERROR_INVALID_LENGTH = 8,
    CHIFF_ERROR_INVALID_ONSET = 9,
    CHIFF_ERROR_ACCENT_OUT_OF_RANGE = 10,
    CHIFF_ERROR_INVALID_SPREAD = 11,
    CHIFF_ERROR_MISSING_DATA = 12,
    CHIFF_ERROR_UNSUPPORTED = 13,
    /// An error of a newer chiff that this interface has no code for yet.
    CHIFF_ERROR_OTHER = 14,
    /// An accent's `boost_db` that is not finite, or above 48 dB.
    CHIFF_ERROR_INVALID_BOOST = 15,
    /// A flute's or a voice's `vibrato` not in 0..=1 (NaN included).
    CHIFF_ERROR_INVALID_VIBRATO = 16,
    /// An organ drawing no stops.
    CHIFF_ERROR_INVALID_REGISTRATION = 17,
    // Unstable, as the voice: what 18 to 20 refuse may change in any
    // release; their numbers are reserved.
    /// A voice's singer with a field outside the box the voice is tested
    /// over.
    CHIFF_ERROR_INVALID_SINGER = 18,
    /// A voice's vowel whose formants lie outside 50 Hz to 10 kHz or do
    /// not rise as its singer sings them.
    CHIFF_ERROR_INVALID_VOWEL = 19,
    /// A voice's `approach_for` below 0.
    CHIFF_ERROR_INVALID_APPROACH = 20,
    // Unstable, as the key: what 21 refuses may change in any release.
    /// A note's `key` outside 0..=127.
    CHIFF_ERROR_INVALID_KEY = 21,
    // Unstable, as level 2: what 22 to 32 refuse may change in any
    // release; their numbers are reserved.
    /// A session's A4 outside 220 to 880 Hz.
    CHIFF_ERROR_INVALID_A4 = 22,
    /// A session's tuning: a Scala text not read, an offset not finite.
    CHIFF_ERROR_INVALID_TUNING = 23,
    /// An event's start before 0.
    CHIFF_ERROR_INVALID_START = 24,
    /// An event's or a track's `gain_db` not finite, or above 48 dB.
    CHIFF_ERROR_INVALID_GAIN = 25,
    /// An event's `weight` not in 0..=1.
    CHIFF_ERROR_INVALID_WEIGHT = 26,
    /// An event the track's style does not take: a chord or an overlap in
    /// a melody, a second event of a single.
    CHIFF_ERROR_INVALID_EVENT = 27,
    // 28, 29 and 31 stood for errors of plans, which are gone.
    /// A harmony's `tempo_factor` not finite, or not above 0.
    CHIFF_ERROR_INVALID_TEMPO_FACTOR = 30,
    /// Audio with a sample that is NaN or an infinity.
    CHIFF_ERROR_INVALID_AUDIO = 32,
    /// An `emphasis` not in -1..=1, or a chord's not one per note.
    CHIFF_ERROR_INVALID_EMPHASIS = 33,
    /// A tune to find chords for that is not in order, or too long.
    CHIFF_ERROR_INVALID_TUNE = 34,
    /// Bytes that are no MIDI file of format 0 or 1, or a broken one.
    CHIFF_ERROR_INVALID_MIDI = 35,
    /// A hand that cannot be written for a track: on another instrument, in
    /// bars out of order, over a lower hand.
    CHIFF_ERROR_INVALID_HAND = 36,
    /// A track's or audio's `pan` not in -1..=1.
    CHIFF_ERROR_INVALID_PAN = 37,
    /// A stereo's level not in 0 to 48 dB, or its delay not in 0 to 10 ms.
    CHIFF_ERROR_INVALID_STEREO = 38,
    /// A room of no known kind, or its amount not in 0 to 1.
    CHIFF_ERROR_INVALID_ROOM = 39,
    /// Notes of a harmony that one player cannot hold at once.
    CHIFF_ERROR_UNREACHABLE_CHORD = 40,
}

/// Where a planning error lies: its track, and its event (its index in the
/// track's `events`), where known.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Place {
    pub track: Option<usize>,
    pub event: Option<usize>,
}

/// A failed call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// One of [`CODES`].
    pub code: i32,
    /// For people: its wording may change.
    pub message: String,
    pub place: Place,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Failure {}

impl Failure {
    /// A failure at no place.
    pub fn new(code: i32, message: impl Into<String>) -> Failure {
        Failure {
            code,
            message: message.into(),
            place: Place::default(),
        }
    }

    /// `error` as a failure to plan a track, with the event it names.
    pub fn planning(error: &Error) -> Failure {
        Failure::from(error).in_track(event_of(error))
    }

    /// The failure at `event` of the one track of a call.
    pub(crate) fn in_track(self, event: Option<usize>) -> Failure {
        let track = Some(0);
        Failure {
            place: Place { track, event },
            ..self
        }
    }

    pub(crate) fn bad_json(error: impl fmt::Display) -> Failure {
        Failure::new(CHIFF_ERROR_BAD_JSON, error.to_string())
    }
}

/// `error` at no place.
impl From<&Error> for Failure {
    fn from(error: &Error) -> Failure {
        Failure::new(code_of(error), error.to_string())
    }
}

impl From<SessionError> for Failure {
    fn from(error: SessionError) -> Failure {
        match error {
            SessionError::Json(error) => Failure::bad_json(error),
            SessionError::Chiff(error) => Failure::from(&error),
        }
    }
}

/// The event of a key's error becomes its place's event.
impl From<ReadError> for Failure {
    fn from(error: ReadError) -> Failure {
        match error {
            ReadError::Json(error) => Failure::bad_json(error),
            ReadError::Key { at, .. } => Failure {
                place: Place {
                    track: None,
                    event: at,
                },
                ..Failure::new(CHIFF_ERROR_INVALID_KEY, error.to_string())
            },
            ReadError::Hand(error) => error.into(),
        }
    }
}

/// In the one track of a call.
impl From<HandFailure> for Failure {
    fn from(error: HandFailure) -> Failure {
        Failure::new(CHIFF_ERROR_INVALID_HAND, error.to_string()).in_track(error.error.event())
    }
}

/// The event `error` names by its `at`.
fn event_of(error: &Error) -> Option<usize> {
    match error {
        Error::InvalidPitch { at, .. }
        | Error::InvalidLength { at, .. }
        | Error::InvalidOnset { at, .. }
        | Error::InvalidEmphasis { at }
        | Error::InvalidSpread { at }
        | Error::InvalidVowel { at }
        | Error::InvalidKey { at, .. }
        | Error::InvalidGain { at, .. } => *at,
        Error::InvalidStart { at, .. }
        | Error::InvalidWeight { at, .. }
        | Error::InvalidEvent { at }
        | Error::UnreachableChord { at, .. } => Some(*at),
        _ => None,
    }
}

fn code_of(error: &Error) -> i32 {
    match error {
        Error::InvalidSampleRate(_) => CHIFF_ERROR_INVALID_SAMPLE_RATE,
        Error::InvalidPitch { .. } => CHIFF_ERROR_INVALID_PITCH,
        Error::InvalidLength { .. } => CHIFF_ERROR_INVALID_LENGTH,
        Error::InvalidOnset { .. } => CHIFF_ERROR_INVALID_ONSET,
        Error::AccentOutOfRange { .. } => CHIFF_ERROR_ACCENT_OUT_OF_RANGE,
        Error::InvalidSpread { .. } => CHIFF_ERROR_INVALID_SPREAD,
        Error::InvalidBoost { .. } => CHIFF_ERROR_INVALID_BOOST,
        Error::InvalidVibrato { .. } => CHIFF_ERROR_INVALID_VIBRATO,
        Error::MissingData(_) => CHIFF_ERROR_MISSING_DATA,
        Error::Unsupported { .. } => CHIFF_ERROR_UNSUPPORTED,
        Error::InvalidRegistration => CHIFF_ERROR_INVALID_REGISTRATION,
        Error::InvalidSinger { .. } => CHIFF_ERROR_INVALID_SINGER,
        Error::InvalidVowel { .. } => CHIFF_ERROR_INVALID_VOWEL,
        Error::InvalidApproach { .. } => CHIFF_ERROR_INVALID_APPROACH,
        Error::InvalidKey { .. } => CHIFF_ERROR_INVALID_KEY,
        Error::InvalidA4(_) => CHIFF_ERROR_INVALID_A4,
        Error::InvalidTuning { .. } => CHIFF_ERROR_INVALID_TUNING,
        Error::InvalidStart { .. } => CHIFF_ERROR_INVALID_START,
        Error::InvalidGain { .. } => CHIFF_ERROR_INVALID_GAIN,
        Error::InvalidWeight { .. } => CHIFF_ERROR_INVALID_WEIGHT,
        Error::InvalidEvent { .. } => CHIFF_ERROR_INVALID_EVENT,
        Error::InvalidTempoFactor { .. } => CHIFF_ERROR_INVALID_TEMPO_FACTOR,
        Error::InvalidAudio { .. } => CHIFF_ERROR_INVALID_AUDIO,
        Error::InvalidEmphasis { .. } => CHIFF_ERROR_INVALID_EMPHASIS,
        Error::InvalidPan { .. } => CHIFF_ERROR_INVALID_PAN,
        Error::InvalidStereo { .. } => CHIFF_ERROR_INVALID_STEREO,
        Error::InvalidRoom { .. } => CHIFF_ERROR_INVALID_ROOM,
        Error::UnreachableChord { .. } => CHIFF_ERROR_UNREACHABLE_CHORD,
        _ => CHIFF_ERROR_OTHER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_an_error_of_planning() {
        let error = Error::InvalidEvent { at: 5 };
        let failure = Failure::planning(&error);
        assert_eq!(failure.code, CHIFF_ERROR_INVALID_EVENT);
        assert_eq!(
            (failure.place.track, failure.place.event),
            (Some(0), Some(5))
        );
        assert_eq!(failure.message, error.to_string());
        assert_eq!(Failure::from(&error).place, Place::default());
    }
}
