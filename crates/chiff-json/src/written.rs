//! What the interfaces return as JSON: notes `chiff-score` wrote and chords it
//! found, in the shape doc/c-interface.md gives.

use chiff::{Event, Hand, Pitch, Track, TrackNote};
use serde::Serialize;

use crate::failure::{CHIFF_ERROR_OTHER, Failure};
use crate::request::score::{parse_fuller, parse_scored, parse_tune};

/// The left hand `left_hand` describes, written under the track `track`
/// describes: its notes as a JSON array of events, in order of start, then
/// of pitch; empty where none can be made up. A failure to read the track
/// is in track 0.
pub fn left_hand_json(track: &str, left_hand: &str) -> Result<String, Failure> {
    let left_hand =
        parse_scored(left_hand).map_err(|e| Failure::bad_json(format!("left_hand: {e}")))?;
    added_json(crate::track(track)?, |track| left_hand.play_under(track))
}

/// The notes for the right hand `right_hand` describes, written under the
/// melody of the track `track` describes, as [`left_hand_json`] returns them.
pub fn right_hand_json(track: &str, right_hand: &str) -> Result<String, Failure> {
    let right_hand =
        parse_fuller(right_hand).map_err(|e| Failure::bad_json(format!("right_hand: {e}")))?;
    added_json(crate::track(track)?, |track| right_hand.play_with(track))
}

/// Chords for the tune `tune` describes, as a JSON array in the shape of the
/// `chords` of a hand, but in ticks; empty where there are none.
pub fn chords_json(tune: &str) -> Result<String, Failure> {
    let tune = parse_tune(tune).map_err(|e| Failure::bad_json(format!("tune: {e}")))?;
    serde_json::to_string(&tune.chords())
        .map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

/// The notes `write` adds after the events of `track`.
fn added_json(track: Track, write: impl FnOnce(Track) -> Track) -> Result<String, Failure> {
    let written = track.events.len();
    let added = write(track).events.split_off(written);
    let mut notes: Vec<NoteOut> = added.iter().map(NoteOut::of).collect();
    notes.sort_by_key(|note| (note.start, note.pitch));
    let events: Vec<EventOut> = notes.into_iter().map(EventOut::Note).collect();
    serde_json::to_string(&events).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

/// An event of a track, as `request::track` reads it.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum EventOut {
    Note(NoteOut),
}

#[derive(Serialize)]
struct NoteOut {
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

fn is_zero(number: &f64) -> bool {
    *number == 0.0
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum PitchOut {
    Key(u8),
}

impl NoteOut {
    fn of(event: &Event) -> NoteOut {
        let Event::Note(TrackNote {
            pitch: Pitch::Key(key),
            start,
            length,
            gain_db,
            weight,
            hand,
            emphasis,
            ..
        }) = *event
        else {
            unreachable!("a hand is written as notes on keys");
        };
        NoteOut {
            pitch: PitchOut::Key(key),
            start: start.0,
            length: length.0,
            gain_db,
            weight,
            hand: match hand {
                Hand::Upper => "upper",
                Hand::Lower => "lower",
                _ => unreachable!("chiff-score writes for two hands"),
            },
            emphasis,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::failure::CHIFF_ERROR_BAD_JSON;

    /// Tunes made up at random, with the chords the harmoniser in Tontreffer
    /// that chiff's was ported from finds for them.
    #[test]
    fn finds_the_chords_tontreffer_does() {
        let mut checked = 0;
        for line in include_str!("../fixtures/chords.jsonl").lines() {
            let case: Value = serde_json::from_str(line).unwrap();
            let tune = case["tune"].to_string();
            let chords: Value = serde_json::from_str(&chords_json(&tune).unwrap()).unwrap();
            assert_eq!(chords, case["chords"], "{tune}");
            checked += 1;
        }
        assert_eq!(checked, 59);
    }

    #[test]
    fn refuses_a_tune_it_cannot_read() {
        let key = r#""key": {"tonic": 0, "mode": "major"}, "quarter": 4"#;
        for (tune, says) in [
            ("{}".into(), "tune: missing field"),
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
        let nothing = format!(r#"{{{key}, "notes": []}}"#);
        assert_eq!(chords_json(&nothing).unwrap(), "[]");
    }
}
