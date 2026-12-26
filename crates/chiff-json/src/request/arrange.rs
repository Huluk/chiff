//! A left hand to write under a track, notes to write for its right one and a
//! tune to find chords for, read from JSON, in the shape
//! doc/c-interface.md gives ("The arrangement"), by the rules of the request.

use chiff::arrange::{
    Bars, Chant, Chord, ChordKind, Figure, Harmony, Key, Metre, Mode, Tune, TuneError, TuneNote,
    left_hand, right_hand,
};
use chiff::{Micros, Track};
use serde::de::{Deserializer, Error, Unexpected};
use serde::{Deserialize, Serialize};

use super::track::{amount, division};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ArrangedJson {
    bars: Vec<i64>,
    beats: u8,
    #[serde(default = "division")]
    division: u8,
    #[serde(default)]
    figure: Option<FigureJson>,
    #[serde(default)]
    key: Option<KeyJson>,
    #[serde(default)]
    chords: Option<Vec<(i64, ChordJson)>>,
    #[serde(default)]
    alone: bool,
}

/// Notes under a melody for the hand that plays it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FullerJson {
    bars: Vec<i64>,
    beats: u8,
    #[serde(default = "division")]
    division: u8,
    #[serde(default = "amount")]
    amount: f64,
    #[serde(default)]
    key: Option<KeyJson>,
    #[serde(default)]
    chords: Option<Vec<(i64, ChordJson)>>,
}

/// A tune and its key, if known.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TuneJson {
    #[serde(default)]
    key: Option<KeyJson>,
    notes: Vec<TuneNoteJson>,
    quarter: i64,
    #[serde(default)]
    end: Option<i64>,
    #[serde(default)]
    metre: Option<MetreJson>,
    #[serde(default)]
    downbeat: i64,
    #[serde(default)]
    metre_changes: Vec<(i64, MetreJson)>,
    #[serde(default)]
    caesuras: Vec<(i64, i64)>,
    #[serde(default)]
    chant: Option<ChantJson>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TuneNoteJson {
    #[serde(deserialize_with = "midi_key")]
    key: u8,
    start: i64,
    length: i64,
    #[serde(default)]
    phrase_end: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MetreJson {
    beats: u32,
    unit: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChantJson {
    #[serde(default)]
    neumes: Option<Vec<i64>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FigureJson {
    Broken,
    BassAndChords,
    Held,
    Hymn,
    MovingBass,
    OpenFifths,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyJson {
    #[serde(deserialize_with = "pitch_class")]
    tonic: u8,
    mode: ModeJson,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum ModeJson {
    Major,
    Minor,
    Dorian,
    Mixolydian,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChordJson {
    #[serde(deserialize_with = "pitch_class")]
    root: u8,
    kind: ChordKindJson,
}

#[derive(Deserialize, Serialize)]
enum ChordKindJson {
    #[serde(rename = "major")]
    Major,
    #[serde(rename = "minor")]
    Minor,
    #[serde(rename = "7")]
    Seventh,
    #[serde(rename = "m7")]
    MinorSeventh,
    #[serde(rename = "maj7")]
    MajorSeventh,
    #[serde(rename = "dim")]
    Diminished,
    #[serde(rename = "6")]
    Sixth,
    #[serde(rename = "m6")]
    MinorSixth,
    #[serde(rename = "m7b5")]
    HalfDiminished,
    #[serde(rename = "7b5")]
    SeventhFlatFive,
}

fn pitch_class<'de, D: Deserializer<'de>>(from: D) -> Result<u8, D::Error> {
    let class = u8::deserialize(from)?;
    if class > 11 {
        let found = Unexpected::Unsigned(class.into());
        return Err(D::Error::invalid_value(found, &"a pitch class, 0 to 11"));
    }
    Ok(class)
}

fn midi_key<'de, D: Deserializer<'de>>(from: D) -> Result<u8, D::Error> {
    let key = u8::deserialize(from)?;
    if key > 127 {
        let found = Unexpected::Unsigned(key.into());
        return Err(D::Error::invalid_value(found, &"a MIDI key, 0 to 127"));
    }
    Ok(key)
}

/// Reads a tune to find chords for from its JSON.
pub(crate) fn parse_tune(json: &str) -> Result<TuneJson, serde_json::Error> {
    serde_json::from_str(json)
}

/// Reads a left hand to write from its JSON.
pub(crate) fn parse_left_hand(json: &str) -> Result<ArrangedJson, serde_json::Error> {
    serde_json::from_str(json)
}

/// Reads notes to write for the right hand from their JSON.
pub(crate) fn parse_fuller(json: &str) -> Result<FullerJson, serde_json::Error> {
    serde_json::from_str(json)
}

/// The bars that start, and at last end, at `starts`.
fn bars(starts: Vec<i64>, beats: u8, division: u8) -> Bars {
    Bars::new(starts.into_iter().map(Micros).collect(), beats).division(division)
}

/// What is known of the harmony.
fn harmony(key: Option<KeyJson>, chords: Option<Vec<(i64, ChordJson)>>) -> Harmony {
    let mut given = Harmony::default();
    if let Some(key) = key {
        given = given.key(Key::new(key.tonic, key.mode.into()));
    }
    if let Some(chords) = chords {
        let chords = chords.into_iter().map(|(start, chord)| {
            let chord = Chord::new(chord.root, chord.kind.into());
            (Micros(start), chord)
        });
        given = given.chords(chords.collect());
    }
    given
}

impl TuneJson {
    /// Its chords, each with its start in ticks.
    pub(crate) fn chords(self, key: Key) -> Result<Vec<(i64, ChordJson)>, TuneError> {
        let chords = chiff::arrange::chords(&self.read(), key)?.into_iter();
        Ok(chords.map(|(tick, chord)| (tick, chord.into())).collect())
    }

    pub(crate) fn key(&self) -> Option<Key> {
        let key = self.key.as_ref()?;
        Some(Key::new(key.tonic, key.mode.into()))
    }

    pub(crate) fn downbeat(self) -> Result<i64, TuneError> {
        chiff::arrange::downbeat(&self.read())
    }

    fn read(self) -> Tune {
        let notes = self.notes.into_iter().map(|note| {
            let read = TuneNote::new(note.key, note.start, note.length);
            if note.phrase_end {
                read.phrase_end()
            } else {
                read
            }
        });
        let changes = self.metre_changes.into_iter();
        let mut tune = Tune::new(notes.collect(), self.quarter)
            .downbeat(self.downbeat)
            .metre_changes(changes.map(|(tick, metre)| (tick, metre.into())).collect())
            .caesuras(self.caesuras);
        tune.end = self.end;
        if let Some(metre) = self.metre {
            tune.metre = metre.into();
        }
        tune.chant = self.chant.map(|chant| {
            let mut read = Chant::default();
            read.neumes = chant.neumes;
            read
        });
        tune
    }
}

impl From<MetreJson> for Metre {
    fn from(json: MetreJson) -> Metre {
        Metre::new(json.beats, json.unit)
    }
}

impl From<Chord> for ChordJson {
    fn from(chord: Chord) -> ChordJson {
        let kind = match chord.kind {
            ChordKind::Major => ChordKindJson::Major,
            ChordKind::Minor => ChordKindJson::Minor,
            ChordKind::Seventh => ChordKindJson::Seventh,
            other => unreachable!("chiff::arrange finds no {other:?}"),
        };
        ChordJson {
            root: chord.root,
            kind,
        }
    }
}

impl FullerJson {
    /// `track` with the notes added after its events.
    pub(crate) fn play_with(self, track: Track) -> Track {
        let bars = bars(self.bars, self.beats, self.division);
        let given = harmony(self.key, self.chords);
        right_hand(track, &bars, self.amount, &given)
    }
}

impl ArrangedJson {
    /// Whether the melody is left out of the track it is played under.
    pub(crate) fn is_alone(&self) -> bool {
        self.alone
    }

    /// `track` with the left hand added after its events.
    pub(crate) fn play_under(self, track: Track) -> Track {
        let bars = bars(self.bars, self.beats, self.division);
        let figure = match self.figure {
            None => Figure::usual(&track.instrument),
            Some(FigureJson::Broken) => Figure::Broken,
            Some(FigureJson::BassAndChords) => Figure::BassAndChords,
            Some(FigureJson::Held) => Figure::Held,
            Some(FigureJson::Hymn) => Figure::Hymn,
            Some(FigureJson::MovingBass) => Figure::MovingBass,
            Some(FigureJson::OpenFifths) => Figure::OpenFifths,
        };
        let given = harmony(self.key, self.chords);
        left_hand(track, &bars, figure, &given)
    }
}

impl From<ModeJson> for Mode {
    fn from(json: ModeJson) -> Mode {
        match json {
            ModeJson::Major => Mode::Major,
            ModeJson::Minor => Mode::Minor,
            ModeJson::Dorian => Mode::Dorian,
            ModeJson::Mixolydian => Mode::Mixolydian,
        }
    }
}

impl From<ChordKindJson> for ChordKind {
    fn from(json: ChordKindJson) -> ChordKind {
        match json {
            ChordKindJson::Major => ChordKind::Major,
            ChordKindJson::Minor => ChordKind::Minor,
            ChordKindJson::Seventh => ChordKind::Seventh,
            ChordKindJson::MinorSeventh => ChordKind::MinorSeventh,
            ChordKindJson::MajorSeventh => ChordKind::MajorSeventh,
            ChordKindJson::Diminished => ChordKind::Diminished,
            ChordKindJson::Sixth => ChordKind::Sixth,
            ChordKindJson::MinorSixth => ChordKind::MinorSixth,
            ChordKindJson::HalfDiminished => ChordKind::HalfDiminished,
            ChordKindJson::SeventhFlatFive => ChordKind::SeventhFlatFive,
        }
    }
}
