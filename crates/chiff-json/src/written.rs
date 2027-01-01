//! What the interfaces return as JSON: notes and strums `chiff::arrange` wrote and
//! chords it found, in the shape doc/dev/json.md gives.

use chiff::arrange::{Chord, Strum, TuneError, voicings};
use chiff::{Direction, Event, Hand, Pitch, Spread, Strength, Track, TrackHit, TrackNote};
use serde::Serialize;

use crate::failure::{CHIFF_ERROR_INVALID_TUNE, CHIFF_ERROR_OTHER, Failure};
use crate::request::arrange::{
    ChordJson, HandFailure, TuneJson, parse_chords, parse_fingerstyle, parse_fuller, parse_grip,
    parse_left_hand, parse_strumming, parse_tune,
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

/// The notes a guitar accompanies the tune of the track `track` describes with, as
/// `fingerstyle` says, as [`left_hand_json`] returns them.
pub fn fingerstyle_json(track: &str, fingerstyle: &str) -> Result<String, Failure> {
    let fingerstyle = parse_fingerstyle(fingerstyle)
        .map_err(|e| Failure::bad_json(format!("fingerstyle: {e}")))?;
    added_json(crate::track(track)?, |track| {
        Ok(fingerstyle.play_with(track)?.0)
    })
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

/// The keys to play each of the chords `chords` describes on, a JSON array of chords one
/// after another: a JSON array of arrays of MIDI keys.
pub fn voicings_json(chords: &str) -> Result<String, Failure> {
    let chords = parse_chords(chords).map_err(|e| Failure::bad_json(format!("chords: {e}")))?;
    let chords: Vec<Chord> = chords.iter().map(ChordJson::read).collect();
    serde_json::to_string(&voicings(&chords))
        .map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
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

/// The strums of a guitar for the tune `tune` describes, by the chords of
/// `strumming`, as a JSON array in order; empty without notes or chords.
pub fn strums_json(tune: &str, strumming: &str) -> Result<String, Failure> {
    let strumming =
        parse_strumming(strumming).map_err(|e| Failure::bad_json(format!("strumming: {e}")))?;
    let tune = read_tune(tune)?;
    let (chords, strumming) = strumming.read().map_err(|e| Failure::from(&e))?;
    let strums = tune.strums(&chords, &strumming).map_err(invalid_tune)?;
    let strums: Vec<StrumOut> = strums.iter().map(StrumOut::of).collect();
    serde_json::to_string(&strums).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

/// The keys of a guitar's grip of the chord `grip` describes, as a JSON array,
/// rising.
pub fn grip_json(grip: &str) -> Result<String, Failure> {
    let grip = parse_grip(grip).map_err(|e| Failure::bad_json(format!("grip: {e}")))?;
    let keys = grip.keys().map_err(|e| Failure::from(&e))?;
    serde_json::to_string(&keys).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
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

#[derive(Serialize)]
pub(crate) struct HitOut {
    start: i64,
    strength: &'static str,
    gain_db: f64,
}

/// A stroke of a guitar, in ticks.
#[derive(Serialize)]
struct StrumOut<'a> {
    keys: &'a [u8],
    start: i64,
    length: i64,
    direction: &'static str,
    gain_db: f64,
    emphasis: f64,
    #[serde(skip_serializing_if = "is_open")]
    palm_mute: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    spread: Option<SpreadOut>,
}

/// Other than natural.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum SpreadOut {
    Offsets(Vec<i64>),
}

impl StrumOut<'_> {
    fn of(strum: &Strum) -> StrumOut<'_> {
        StrumOut {
            keys: &strum.keys,
            start: strum.start,
            length: strum.length,
            direction: match strum.direction {
                Direction::Rising => "rising",
                Direction::Falling => "falling",
                _ => unreachable!("strums go down or up"),
            },
            gain_db: strum.gain_db,
            emphasis: strum.emphasis,
            palm_mute: strum.palm_mute.firmness(),
            spread: match &strum.spread {
                Spread::Natural => None,
                Spread::Offsets(offsets) => {
                    Some(SpreadOut::Offsets(offsets.iter().map(|at| at.0).collect()))
                }
                _ => unreachable!("strums are spread naturally or by offsets"),
            },
        }
    }
}

fn is_open(palm_mute: &u8) -> bool {
    *palm_mute == 0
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

impl EventOut {
    /// Of a note or a hit, all that `chiff::arrange` and `chiff-midi` write.
    pub(crate) fn of(event: &Event) -> EventOut {
        match event {
            Event::Note(note) => EventOut::Note(NoteOut::of(note)),
            Event::Hit(hit) => EventOut::Hit(HitOut::of(hit)),
            _ => unreachable!("only notes and hits are written"),
        }
    }

    /// Its start, then its key.
    fn place(&self) -> (i64, u8) {
        match self {
            EventOut::Note(note) => {
                let (PitchOut::Key(key) | PitchOut::Exact { key, .. }) = note.pitch;
                (note.start, key)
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
            pitch: match note.pitch {
                Pitch::Key(key) => PitchOut::Key(key),
                Pitch::Exact { key, cents } => PitchOut::Exact { key, cents },
                _ => unreachable!("notes are written on keys"),
            },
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
    use crate::failure::{CHIFF_ERROR_BAD_JSON, CHIFF_ERROR_INVALID_TUNING};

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
    fn writes_strums_and_grips() {
        let notes: Vec<Value> = (0..3)
            .map(|i| json!({"key": 60, "start": 4 * i, "length": 4}))
            .collect();
        let tune = json!({"quarter": 4, "notes": notes, "metre": {"beats": 3, "unit": 4}});
        let tune = tune.to_string();
        let chord = r#"{"root": 0, "kind": "major"}"#;
        let written = |more: &str| {
            let strumming = format!(r#"{{"chords": [[0, {chord}]]{more}}}"#);
            strums_json(&tune, &strumming)
        };
        let strums: Value = serde_json::from_str(&written("").unwrap()).unwrap();
        let expected = json!([
            {"keys": [48, 52, 55, 60, 64], "start": 0, "length": 12,
             "direction": "rising", "gain_db": 0.0, "emphasis": 0.0},
            {"keys": [52, 55, 60, 64], "start": 4, "length": 4,
             "direction": "rising", "gain_db": -2.6, "emphasis": -0.1},
            {"keys": [52, 55, 60, 64], "start": 8, "length": 4,
             "direction": "rising", "gain_db": -3.1, "emphasis": -0.1},
        ]);
        assert_eq!(strums, expected);
        let styled = |style: &str| -> Value {
            let strums = written(&format!(r#", "style": "{style}""#)).unwrap();
            serde_json::from_str(&strums).unwrap()
        };
        assert_eq!(styled("folk"), expected);
        assert_eq!(styled("calm")[1]["start"], 4);
        assert_eq!(styled("jig")[1]["start"], 4);
        assert_eq!(styled("bass_and_strum")[0]["keys"], json!([48]));
        let rock = &styled("rock")[0];
        assert_eq!(
            (&rock["palm_mute"], &rock["spread"]),
            (&json!(50), &Value::Null)
        );
        let bossa = &styled("bossa_nova")[1];
        assert_eq!(bossa["spread"], json!({"offsets": [0, 0, 0]}));
        // The fifth on the second beat.
        assert_eq!(styled("habanera")[2]["keys"], json!([43]));
        let sour = r#", "tuning": {"table": {"twelve": [0, 0, 0, 0, 0, 0, 0, -20, 0, 0, 0, 0]}}"#;
        let two = written(&format!("{sour}, \"from\": -2")).unwrap();
        assert!(two.starts_with(r#"[{"keys":[48,52],"start":-2,"length":2,"direction":"falling""#));
        assert_eq!(strums_json(&tune, r#"{"chords": []}"#).unwrap(), "[]");
        let grip = |more: &str| grip_json(&format!(r#"{{"chord": {chord}{more}}}"#));
        assert_eq!(grip("").unwrap(), "[48,52,55,60,64]");
        assert_eq!(grip(sour).unwrap(), "[48,52]");

        let scala = r#", "tuning": {"table": {"scala": {"scl": "?"}}}"#;
        for (failure, code, says) in [
            (
                strums_json(&tune, "{}"),
                CHIFF_ERROR_BAD_JSON,
                "strumming: missing field",
            ),
            (
                written(r#", "style": "polka""#),
                CHIFF_ERROR_BAD_JSON,
                "strumming: unknown variant `polka`",
            ),
            (
                strums_json("{}", r#"{"chords": []}"#),
                CHIFF_ERROR_BAD_JSON,
                "tune: missing field",
            ),
            (
                written(r#", "from": 400004"#),
                CHIFF_ERROR_INVALID_TUNE,
                "tune: strums from 400004",
            ),
            (written(scala), CHIFF_ERROR_INVALID_TUNING, ""),
            (grip(scala), CHIFF_ERROR_INVALID_TUNING, ""),
            (grip_json("{}"), CHIFF_ERROR_BAD_JSON, "grip: missing field"),
        ] {
            let failure = failure.unwrap_err();
            assert_eq!(failure.code, code, "{failure}");
            assert!(failure.message.starts_with(says), "{failure}");
        }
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
    fn voices_every_kind_of_chord() {
        let kinds = [
            "major", "minor", "7", "m7", "maj7", "dim", "6", "m6", "m7b5", "7b5", "sus2", "sus4",
            "add9", "aug", "dim7", "9", "m9", "maj9",
        ];
        let chords = kinds.map(|kind| json!({"root": 9, "kind": kind}));
        let voiced = voicings_json(&json!(chords).to_string()).unwrap();
        let voiced: Vec<Vec<u8>> = serde_json::from_str(&voiced).unwrap();
        assert_eq!(voiced.len(), kinds.len());
        for (keys, kind) in voiced.iter().zip(kinds) {
            let notes = match kind {
                "major" | "minor" | "dim" | "sus2" | "sus4" | "aug" => 3,
                "9" | "m9" | "maj9" => 5,
                _ => 4,
            };
            assert_eq!(keys.len(), 1 + notes, "{kind}");
            assert_eq!(keys[0], 45);
        }
        // A/C♯, and A over a bass left out.
        let over = |bass| json!([{"root": 9, "kind": "major", "bass": bass}]).to_string();
        assert_eq!(voicings_json(&over(json!(1))).unwrap(), "[[49,57,61,64]]");
        assert_eq!(
            voicings_json(&over(json!(null))).unwrap(),
            "[[45,57,61,64]]"
        );
        let refused = voicings_json(&over(json!(12))).unwrap_err();
        assert!(refused.message.contains("a pitch class, 0 to 11"));
        assert_eq!(voicings_json("[]").unwrap(), "[]");
        for (chords, says) in [
            ("{}", "chords: invalid type"),
            (r#"[{"root": 0}]"#, "missing field `kind`"),
            (r#"[{"root": 0, "kind": "sus"}]"#, "unknown variant `sus`"),
            (r#"[{"root": 12, "kind": "7"}]"#, "a pitch class, 0 to 11"),
        ] {
            let failure = voicings_json(chords).unwrap_err();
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
            [0, "trill"], [0, "closed_trill"], [0, "mordent"], [0, "turn"], [0, "cut"], [0, "strike"],
            [0, "roll"], [0, "shake"], [0, "short_shake"], [0, "strike_up"],
            [0, "lean_above"], [0, "lean_below"], [0, "port_de_voix"], [0, {"run": {"notes": 3, "parts": 8}}], [0, {"second_voice": 5}],
            [0, {"rolled_chord": [3, 8, 12]}], [0, {"falling_chord": [4, 9, 0]}]]);
        let track = json!({"instrument": {"harp": {}}, "style": "melody", "events": [],
            "ornaments": {"given": given}});
        assert_eq!(signs(&track), given);
    }
}
