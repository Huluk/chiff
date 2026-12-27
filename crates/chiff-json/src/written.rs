//! What the interfaces return as JSON: notes `chiff::arrange` wrote and chords it
//! found, in the shape doc/dev/json.md gives.

use chiff::arrange::{StruckChord, TuneError, block_chords};
use chiff::{Event, Hand, Pitch, Strength, Track, TrackChord, TrackHit, TrackNote};
use serde::Serialize;

use crate::failure::{CHIFF_ERROR_INVALID_TUNE, CHIFF_ERROR_OTHER, Failure};
use crate::request::arrange::{
    HandFailure, StruckChordJson, TuneJson, parse_fuller, parse_left_hand, parse_strikes,
    parse_tune,
};
use crate::request::track::parse_signs;

/// The left hand `left_hand` describes, written under the track `track`
/// describes: its notes as a JSON array of events, in order of start, then
/// of pitch; empty without a note or a chord in its bars. A failure to read the
/// track or to write under it is in track 0.
pub fn left_hand_json(track: &str, left_hand: &str) -> Result<String, Failure> {
    let left_hand =
        parse_left_hand(left_hand).map_err(|e| Failure::bad_json(format!("left_hand: {e}")))?;
    added_json(crate::track(track)?, |track| {
        left_hand.harmonize(&track)?.play_under(track)
    })
}

/// The notes for the right hand `right_hand` describes, written under the
/// melody of the track `track` describes, as [`left_hand_json`] returns them.
pub fn right_hand_json(track: &str, right_hand: &str) -> Result<String, Failure> {
    let right_hand =
        parse_fuller(right_hand).map_err(|e| Failure::bad_json(format!("right_hand: {e}")))?;
    added_json(crate::track(track)?, |track| right_hand.play_with(track))
}

/// The chords `strikes` describes, a JSON array of chords with their starts and lengths,
/// as `block_chords` plays them: a JSON array of events, one for each, in their order.
pub fn block_chords_json(strikes: &str) -> Result<String, Failure> {
    let strikes = parse_strikes(strikes).map_err(|e| Failure::bad_json(format!("strikes: {e}")))?;
    let strikes: Vec<StruckChord> = strikes.iter().map(StruckChordJson::read).collect();
    let chords = block_chords(&strikes);
    let events: Vec<EventOut> = chords.iter().map(EventOut::of_chord).collect();
    serde_json::to_string(&events).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

/// The ornaments the track `track` describes is played with, as a JSON array in
/// the shape of its `given` ones, each with the place of its event; empty
/// without any. A failure to read the track is in track 0.
pub fn ornaments_json(track: &str) -> Result<String, Failure> {
    let signs = parse_signs(track).map_err(crate::in_track)?;
    serde_json::to_string(&signs).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

/// Chords for the tune `tune` describes, as a JSON array in the shape of the
/// `chords` of a hand, but in ticks; empty for a tune without notes.
pub fn chords_json(tune: &str) -> Result<String, Failure> {
    let tune = read_tune(tune)?;
    let key = tune
        .key()
        .ok_or_else(|| Failure::bad_json("tune: missing field `key`"))?;
    let chords = tune.chords(key).map_err(invalid_tune)?;
    serde_json::to_string(&chords).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

/// The key of the tune `tune` describes, guessed, in the shape of its `key`, which
/// is not read; `null` for a tune without notes.
pub fn key_json(tune: &str) -> Result<String, Failure> {
    let key = read_tune(tune)?.guess_key().map_err(invalid_tune)?;
    serde_json::to_string(&key).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

/// The tick of the first bar line of the tune `tune` describes, whose `key` and
/// `downbeat` are not needed.
pub fn downbeat(tune: &str) -> Result<i64, Failure> {
    read_tune(tune)?.downbeat().map_err(invalid_tune)
}

fn read_tune(json: &str) -> Result<TuneJson, Failure> {
    parse_tune(json).map_err(|e| Failure::bad_json(format!("tune: {e}")))
}

fn invalid_tune(error: TuneError) -> Failure {
    Failure::new(CHIFF_ERROR_INVALID_TUNE, format!("tune: {error}"))
}

/// The notes `write` adds after the events of `track`.
fn added_json(
    track: Track,
    write: impl FnOnce(Track) -> Result<Track, HandFailure>,
) -> Result<String, Failure> {
    let written = track.events.len();
    let added = write(track)?.events.split_off(written);
    let mut events: Vec<EventOut> = added.iter().map(EventOut::of).collect();
    events.sort_by_key(EventOut::place);
    serde_json::to_string(&events).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

/// An event of a track, as `request::track` reads it.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EventOut {
    Note(NoteOut),
    Chord(ChordOut),
    Hit(HitOut),
}

#[derive(Serialize)]
pub(crate) struct NoteOut {
    pitch: PitchOut,
    start: i64,
    length: i64,
    gain_db: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    weight: Option<f64>,
    hand: &'static str,
    #[serde(skip_serializing_if = "is_zero")]
    emphasis: f64,
}

/// A chord with nothing but its notes and times, as `block_chords` writes it.
#[derive(Serialize)]
pub(crate) struct ChordOut {
    pitches: Vec<PitchOut>,
    start: i64,
    length: i64,
    gain_db: f64,
}

#[derive(Serialize)]
pub(crate) struct HitOut {
    start: i64,
    strength: &'static str,
    gain_db: f64,
}

fn is_zero(number: &f64) -> bool {
    *number == 0.0
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum PitchOut {
    Key(u8),
    Exact { key: u8, cents: f64 },
}

impl PitchOut {
    fn of(pitch: Pitch) -> PitchOut {
        match pitch {
            Pitch::Key(key) => PitchOut::Key(key),
            Pitch::Exact { key, cents } => PitchOut::Exact { key, cents },
            _ => unreachable!("notes are written on keys"),
        }
    }

    fn key(self) -> u8 {
        let (PitchOut::Key(key) | PitchOut::Exact { key, .. }) = self;
        key
    }
}

impl EventOut {
    /// Of a note or a hit, all that the hands and `chiff-midi` write.
    pub(crate) fn of(event: &Event) -> EventOut {
        match event {
            Event::Note(note) => EventOut::Note(NoteOut::of(note)),
            Event::Hit(hit) => EventOut::Hit(HitOut::of(hit)),
            _ => unreachable!("only notes and hits are written"),
        }
    }

    fn of_chord(chord: &TrackChord) -> EventOut {
        EventOut::Chord(ChordOut {
            pitches: chord.pitches.iter().copied().map(PitchOut::of).collect(),
            start: chord.start.0,
            length: chord.length.0,
            gain_db: chord.gain_db,
        })
    }

    /// Its start, then its key, a chord's lowest.
    fn place(&self) -> (i64, u8) {
        match self {
            EventOut::Note(note) => (note.start, note.pitch.key()),
            EventOut::Chord(chord) => {
                let keys = chord.pitches.iter().map(|pitch| pitch.key());
                (chord.start, keys.min().unwrap_or(0))
            }
            EventOut::Hit(hit) => (hit.start, 0),
        }
    }
}

impl HitOut {
    fn of(hit: &TrackHit) -> HitOut {
        HitOut {
            start: hit.start.0,
            strength: match hit.strength {
                Strength::Plain => "plain",
                Strength::Accented => "accented",
                _ => unreachable!("chiff-midi writes these two"),
            },
            gain_db: hit.gain_db,
        }
    }
}

impl NoteOut {
    fn of(note: &TrackNote) -> NoteOut {
        NoteOut {
            pitch: PitchOut::of(note.pitch),
            start: note.start.0,
            length: note.length.0,
            gain_db: note.gain_db,
            weight: note.weight,
            hand: match note.hand {
                Hand::Upper => "upper",
                Hand::Lower => "lower",
                _ => unreachable!("notes are written for two hands"),
            },
            emphasis: note.emphasis,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::failure::CHIFF_ERROR_BAD_JSON;

    /// Tunes made up at random, with the chords and first bar lines the harmoniser
    /// in Tontreffer finds for them. In bars chiff finds chords of its own.
    #[test]
    fn finds_the_downbeats_and_the_chords_under_chant_tontreffer_does() {
        let (mut checked, mut chants) = (0, 0);
        for line in include_str!("../fixtures/chords.jsonl").lines() {
            let case: Value = serde_json::from_str(line).unwrap();
            let tune = case["tune"].to_string();
            let chords: Value = serde_json::from_str(&chords_json(&tune).unwrap()).unwrap();
            if case["tune"]["chant"].is_null() {
                assert!(!chords.as_array().unwrap().is_empty(), "{tune}");
            } else {
                assert_eq!(chords, case["chords"], "{tune}");
                chants += 1;
            }
            assert_eq!(downbeat(&tune).unwrap(), case["downbeat"], "{tune}");
            checked += 1;
        }
        assert_eq!((checked, chants), (59, 12));
    }

    #[test]
    fn writes_the_key_of_every_mode_guessed() {
        let found = |keys: &[u8], signature: Option<i8>| {
            let notes = keys.iter().enumerate();
            let notes: Vec<Value> = notes
                .map(|(i, key)| json!({"key": key, "start": 4 * i, "length": 4}))
                .collect();
            let tune = json!({"quarter": 4, "notes": notes, "signature": signature});
            key_json(&tune.to_string()).unwrap()
        };
        let major = [60, 62, 64, 65, 67, 67, 64, 60];
        assert_eq!(found(&major, None), r#"{"tonic":0,"mode":"major"}"#);
        let dorian = [62, 65, 69, 71, 69, 72, 69, 67, 65, 64, 62];
        assert_eq!(found(&dorian, None), r#"{"tonic":2,"mode":"dorian"}"#);
        assert_eq!(found(&dorian, Some(-1)), r#"{"tonic":2,"mode":"minor"}"#);
    }

    #[test]
    fn writes_every_kind_of_chord_found_in_bars() {
        let keys = [
            69, 72, 76, 72, 71, 74, 77, 71, 68, 71, 74, 76, 69, 72, 76, 69,
        ];
        let notes = keys.iter().enumerate();
        let notes: Vec<Value> = notes
            .map(|(i, key)| json!({"key": key, "start": 4 * i, "length": 4}))
            .collect();
        let key = json!({"tonic": 9, "mode": "minor"});
        let tune = json!({"key": key, "quarter": 4, "notes": notes});
        let chords: Value = serde_json::from_str(&chords_json(&tune.to_string()).unwrap()).unwrap();
        let expected = json!([
            [0, {"root": 9, "kind": "minor"}],
            [16, {"root": 11, "kind": "dim"}],
            [32, {"root": 4, "kind": "major"}],
            [40, {"root": 4, "kind": "7"}],
            [48, {"root": 9, "kind": "minor"}],
        ]);
        assert_eq!(chords, expected);
    }

    #[test]
    fn refuses_a_tune_it_cannot_read() {
        let key = r#""key": {"tonic": 0, "mode": "major"}, "quarter": 4"#;
        for (tune, says) in [
            ("{}".into(), "tune: missing field"),
            (
                r#"{"notes": [], "quarter": 4}"#.into(),
                "missing field `key`",
            ),
            (
                format!("{{{key}, \"notes\": [], \"meter\": 4}}"),
                "unknown field `meter`",
            ),
            (
                format!(r#"{{{key}, "notes": [{{"key": 128, "start": 0, "length": 4}}]}}"#),
                "a MIDI key, 0 to 127",
            ),
        ] {
            let failure = chords_json(&tune).unwrap_err();
            assert_eq!(failure.code, CHIFF_ERROR_BAD_JSON);
            assert!(failure.message.contains(says), "{}", failure.message);
        }
        let overlapping = format!(
            r#"{{{key}, "notes": [{{"key": 60, "start": 0, "length": 4}},
                {{"key": 62, "start": 3, "length": 4}}]}}"#
        );
        let failure = chords_json(&overlapping).unwrap_err();
        assert_eq!(failure.code, CHIFF_ERROR_INVALID_TUNE);
        assert!(failure.message.starts_with("tune: note 1 "), "{failure}");
        assert_eq!(downbeat(&overlapping).unwrap_err(), failure);
        assert_eq!(downbeat(r#"{"notes": [], "quarter": 4}"#).unwrap(), 0);
        assert_eq!(key_json(&overlapping).unwrap_err(), failure);
        let nothing = format!(r#"{{{key}, "notes": []}}"#);
        assert_eq!(key_json(&nothing).unwrap(), "null");
        let sharps = |n: i32| format!(r#"{{"notes": [], "quarter": 4, "signature": {n}}}"#);
        assert_eq!(key_json(&sharps(7)).unwrap(), "null");
        assert_eq!(
            key_json(&sharps(8)).unwrap_err().code,
            CHIFF_ERROR_INVALID_TUNE
        );
        assert_eq!(
            key_json(&sharps(200)).unwrap_err().code,
            CHIFF_ERROR_BAD_JSON
        );
        assert_eq!(chords_json(&nothing).unwrap(), "[]");
    }

    #[test]
    fn writes_block_chords_that_a_track_takes() {
        let kinds = [
            "major", "minor", "7", "m7", "maj7", "dim", "6", "m6", "m7b5", "7b5",
        ];
        let strike = |(i, kind): (usize, &&str)| json!({"chord": {"root": i, "kind": kind}, "start": 500_000 * i, "length": 400_000});
        let strikes: Vec<Value> = kinds.iter().enumerate().map(strike).collect();
        let written = block_chords_json(&json!(strikes).to_string()).unwrap();
        let events: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(events.as_array().unwrap().len(), kinds.len());
        let track = json!({"instrument": {"piano": {}},
            "style": {"harmony": {"lead": "highest"}}, "events": events});
        let read = crate::track(&track.to_string()).unwrap();
        for (event, i) in read.events.iter().zip(0..) {
            let Event::Chord(chord) = event else {
                panic!("{event:?}");
            };
            let four = !matches!(kinds[i as usize], "major" | "minor" | "dim");
            assert_eq!(chord.pitches.len(), if four { 5 } else { 4 });
            assert_eq!((chord.start.0, chord.length.0), (500_000 * i, 400_000));
        }
        assert_eq!(block_chords_json("[]").unwrap(), "[]");
        for (strikes, says) in [
            ("{}", "strikes: invalid type"),
            (r#"[{"start": 0, "length": 1}]"#, "missing field `chord`"),
            (
                r#"[{"chord": {"root": 0, "kind": "sus4"}, "start": 0, "length": 1}]"#,
                "unknown variant `sus4`",
            ),
            (
                r#"[{"chord": {"root": 12, "kind": "7"}, "start": 0, "length": 1}]"#,
                "a pitch class, 0 to 11",
            ),
        ] {
            let failure = block_chords_json(strikes).unwrap_err();
            assert_eq!(failure.code, CHIFF_ERROR_BAD_JSON);
            assert!(failure.message.contains(says), "{}", failure.message);
        }
    }

    fn signs(track: &Value) -> Value {
        serde_json::from_str(&ornaments_json(&track.to_string()).unwrap()).unwrap()
    }

    /// Those chosen, given back, are played the same: also over a left hand.
    #[test]
    fn returns_the_ornaments_chosen_as_given_takes_them() {
        let note = |(i, key): (usize, &u8)| json!({"note": {"pitch": {"key": key}, "start": 500_000 * i, "length": 500_000}});
        let keys = [
            64, 64, 65, 67, 67, 65, 64, 62, 60, 60, 62, 64, 64, 62, 62, 60,
        ];
        let events: Vec<Value> = keys.iter().enumerate().map(note).collect();
        let bars = [0, 2_000_000, 4_000_000, 6_000_000, 8_000_000];
        let key = json!({"tonic": 0, "mode": "major"});
        let mut names = std::collections::BTreeSet::new();
        for (instrument, seed) in [("harp", 1), ("harp", 2), ("flute", 1), ("piano", 1)] {
            let mut track = json!({"instrument": {instrument: {}}, "style": "melody",
                "seed": seed, "events": events});
            assert_eq!(signs(&track), json!([]));
            if instrument == "piano" {
                track["left_hand"] = json!({"improvised": {"bars": bars, "beats": 4, "key": key}});
            }
            track["ornaments"] = json!({"improvised": {"bars": bars, "beats": 4, "amount": 1.0}});
            let chosen = signs(&track);
            for sign in chosen.as_array().unwrap() {
                let name = sign[1].as_str().map(str::to_owned);
                let name = name.or_else(|| Some(sign[1].as_object()?.keys().next()?.clone()));
                names.insert(name.unwrap());
            }
            let read = |track: &Value| crate::track(&track.to_string()).unwrap();
            let improvised = read(&track);
            track["ornaments"] = json!({"given": chosen});
            assert_eq!(signs(&track), chosen);
            assert_eq!(read(&track), improvised);
            track["ornaments"] = json!("as_written");
            assert_ne!(read(&track), improvised, "{instrument}");
        }
        assert!(names.len() >= 4, "{names:?}");
    }

    #[test]
    fn returns_every_ornament_given() {
        let given = json!([
            [0, "trill"], [0, "mordent"], [0, "turn"], [0, "cut"], [0, "strike"],
            [0, "roll"], [0, "shake"], [0, "short_shake"], [0, "strike_up"],
            [0, "lean_above"], [0, "lean_below"], [0, {"second_voice": 5}],
            [0, {"rolled_chord": [3, 8, 12]}], [0, {"falling_chord": [4, 9, 0]}]]);
        let track = json!({"instrument": {"harp": {}}, "style": "melody", "events": [],
            "ornaments": {"given": given}});
        assert_eq!(signs(&track), given);
    }
}
