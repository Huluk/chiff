//! A MIDI file as JSON: its parts as the tracks `request::track` reads, in the
//! shape doc/dev/json.md gives ("MIDI files").

use chiff::{FluteKind, FluteSound, GuitarKind, Instrument, Lead, PianoPedal, Style, Track};
use chiff_midi::MidiPart;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::failure::{CHIFF_ERROR_INVALID_MIDI, CHIFF_ERROR_OTHER, Failure};
use crate::request;
use crate::written::EventOut;

/// What a caller chooses about a file.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ChoicesJson {
    /// The instrument of each part, in their order; the file's where null or
    /// left out.
    #[serde(default)]
    instruments: Vec<Option<Value>>,
}

#[derive(Serialize)]
struct FileOut {
    bars: Vec<i64>,
    metres: Vec<(i64, MetreOut)>,
    parts: Vec<PartOut>,
}

#[derive(Serialize)]
struct MetreOut {
    beats: u8,
    unit: u8,
}

#[derive(Serialize)]
struct PartOut {
    name: Option<String>,
    file_track: usize,
    channel: u8,
    program: u8,
    percussion: Option<u8>,
    /// None without an instrument.
    track: Option<TrackOut>,
}

#[derive(Serialize)]
struct TrackOut {
    instrument: Value,
    style: Value,
    events: Vec<EventOut>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pedal: Vec<(i64, u8)>,
}

/// The MIDI file `bytes` as JSON, its parts as tracks, played by the
/// instruments `choices` names, JSON too, and by those the file does.
pub fn midi_json(bytes: &[u8], choices: Option<&str>) -> Result<String, Failure> {
    let bad = |e| Failure::bad_json(format!("choices: {e}"));
    let ChoicesJson { instruments } = match choices {
        Some(json) => serde_json::from_str(json).map_err(bad)?,
        None => ChoicesJson::default(),
    };
    // As the caller wrote them, to return, and read.
    let mut chosen = Vec::new();
    for json in instruments {
        chosen.push(match json {
            Some(json) => {
                let read = request::instrument(json.clone()).map_err(bad)?;
                Some((json, read))
            }
            None => None,
        });
    }
    let file = chiff_midi::read(bytes)
        .map_err(|e| Failure::new(CHIFF_ERROR_INVALID_MIDI, e.to_string()))?;
    chosen.resize_with(file.parts.len(), || None);
    let parts = file.parts.iter().zip(chosen);
    let file = FileOut {
        bars: file.bars.iter().map(|at| at.0).collect(),
        metres: file
            .metres
            .iter()
            .map(|(at, metre)| {
                let (beats, unit) = (metre.beats, metre.unit);
                (at.0, MetreOut { beats, unit })
            })
            .collect(),
        parts: parts.map(|(part, chosen)| part_of(part, chosen)).collect(),
    };
    serde_json::to_string(&file).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

fn part_of(part: &MidiPart, chosen: Option<(Value, Instrument)>) -> PartOut {
    let instrument = chosen.or_else(|| part.instrument().map(|i| (written(&i), i)));
    PartOut {
        name: part.name.clone(),
        file_track: part.track,
        channel: part.channel,
        program: part.program,
        percussion: part.percussion,
        track: instrument.map(|(json, instrument)| track_of(json, &part.track(instrument))),
    }
}

fn track_of(instrument: Value, track: &Track) -> TrackOut {
    TrackOut {
        instrument,
        style: match track.style {
            Style::Harmony(Lead::Equal) => json!({"harmony": {"lead": "equal"}}),
            Style::Melody => json!("melody"),
            Style::Hits => json!("hits"),
            _ => unreachable!("chiff-midi writes these three"),
        },
        events: track.events.iter().map(EventOut::of).collect(),
        pedal: track
            .pedal
            .iter()
            .map(|&(at, pedal)| (at.0, percent_of(pedal)))
            .collect(),
    }
}

/// How far down `pedal` is, in per cent.
fn percent_of(pedal: PianoPedal) -> u8 {
    match pedal {
        PianoPedal::DOWN => 100,
        _ => 0,
    }
}

/// An instrument of General MIDI's as `request` reads it; a test reads all of
/// them back.
fn written(instrument: &Instrument) -> Value {
    match instrument {
        Instrument::Piano(_) => json!({"piano": {}}),
        Instrument::Harpsichord(_) => json!({"harpsichord": {}}),
        Instrument::Organ(_) => json!({"organ": {}}),
        Instrument::Guitar(guitar) if guitar.kind == GuitarKind::Classical => {
            json!({"guitar": {"kind": "classical"}})
        }
        Instrument::Guitar(_) => json!({"guitar": {}}),
        Instrument::Harp(_) => json!({"harp": {}}),
        Instrument::Clarinet(_) => json!({"clarinet": {}}),
        Instrument::Flute(flute) if flute.sound == FluteSound::Only(FluteKind::Piccolo) => {
            json!({"flute": {"sound": {"only": "piccolo"}}})
        }
        Instrument::Flute(_) => json!({"flute": {}}),
        Instrument::Claves(_) => json!({"claves": {}}),
        Instrument::Metronome(_) => json!({"metronome": {}}),
        _ => unreachable!("no instrument of General MIDI's"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failure::CHIFF_ERROR_BAD_JSON;

    /// One track at 100 ticks to a quarter of 500 ms.
    fn file(events: &[u8]) -> Vec<u8> {
        let mut bytes = b"MThd\0\0\0\x06\0\0\0\x01\0\x64MTrk".to_vec();
        bytes.extend((events.len() as u32 + 4).to_be_bytes());
        bytes.extend(events);
        bytes.extend([0, 0xff, 0x2f, 0]);
        bytes
    }

    fn read(bytes: &[u8], choices: Option<&str>) -> Value {
        serde_json::from_str(&midi_json(bytes, choices).unwrap()).unwrap()
    }

    /// Every part's track, read as an interface reads one, is that of
    /// `chiff-midi`: of each program and each key of the percussion.
    #[test]
    fn writes_the_tracks_of_every_part() {
        let mut events = vec![0, 0xb0, 64, 127];
        for program in 0..128 {
            events.extend([0, 0xc0, program, 0, 0xe0, 0, 64 + program % 2]);
            events.extend([1, 0x90, 60, 90, 0, 64, 41, 10, 60, 0, 0, 64, 0]);
            events.extend([0, 0x99, program, 100, 1, program, 0]);
        }
        let bytes = file(&events);
        let json = read(&bytes, None);
        let parts = chiff_midi::read(&bytes).unwrap().parts;
        let written = json["parts"].as_array().unwrap();
        assert_eq!((parts.len(), written.len()), (256, 256));
        let mut tracks = 0;
        for (part, json) in parts.iter().zip(written) {
            assert_eq!(json["program"], part.program);
            assert_eq!(json["percussion"], json!(part.percussion));
            let Some(instrument) = part.instrument() else {
                assert_eq!(json["track"], Value::Null);
                continue;
            };
            let track = crate::track(&json["track"].to_string()).unwrap();
            assert_eq!(track, part.track(instrument));
            tracks += 1;
        }
        assert_eq!(tracks, 13);
    }

    #[test]
    fn plays_the_instruments_chosen() {
        let bytes = file(&[
            0, 0xc0, 40, 0, 0x90, 60, 80, 100, 60, 0, 0, 0xc1, 0, 0, 0x91, 60, 80, 100, 60, 0,
        ]);
        let json = read(&bytes, None);
        assert_eq!(json["parts"][0]["track"], Value::Null);
        assert_eq!(json["bars"], json!([0, 2_000_000]));
        assert_eq!(json["metres"], json!([[0, {"beats": 4, "unit": 4}]]));
        let flute = r#"{"flute": {"vibrato": 0.5}}"#;
        let json = read(
            &bytes,
            Some(&format!(r#"{{"instruments": [{flute}, null]}}"#)),
        );
        let flute: Value = serde_json::from_str(flute).unwrap();
        assert_eq!(json["parts"][0]["track"]["instrument"], flute);
        let piano = json!({"piano": {}});
        assert_eq!(json["parts"][1]["track"]["instrument"], piano);
        crate::track(&json["parts"][0]["track"].to_string()).unwrap();
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        let failure = midi_json(b"RIFF", None).unwrap_err();
        assert_eq!(failure.code, CHIFF_ERROR_INVALID_MIDI);
        assert_eq!(failure.message, "not a MIDI file");
        for choices in [
            "",
            r#"{"instrument": []}"#,
            r#"{"instruments": [{"oboe": {}}]}"#,
        ] {
            let failure = midi_json(&file(&[]), Some(choices)).unwrap_err();
            assert_eq!(failure.code, CHIFF_ERROR_BAD_JSON);
            assert!(failure.message.starts_with("choices: "), "{failure}");
        }
    }
}
