//! A left hand to write under a track, notes to write for its right one, a
//! tune to find chords for and how to strum them, read from JSON, in the shape
//! doc/dev/json.md gives, by the rules of the request.

use std::fmt;

use chiff::arrange::{
    Bars, Chant, Chord, ChordKind, Figure, HandError, Harmony, Key, Metre, Mode, RightFigure,
    Strum, StrumStyle, Strumming, Tune, TuneError, TuneNote, fingerstyle, grip, left_hand,
    right_hand, strums, track_chords,
};
use chiff::{Error as ChiffError, Micros, Track};
use serde::de::{Deserializer, Error, Unexpected};
use serde::{Deserialize, Serialize};

use super::track::{TuningJson, amount, division, table};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ArrangedJson {
    bars: Vec<i64>,
    beats: u8,
    #[serde(default = "division")]
    division: u8,
    #[serde(default)]
    figure: Option<FigureJson>,
    key: KeyJson,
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
    #[serde(default)]
    figure: Option<RightFigureJson>,
    /// Of the notes under a piano's melody without a figure.
    #[serde(default = "amount")]
    amount: f64,
    key: KeyJson,
    #[serde(default)]
    chords: Option<Vec<(i64, ChordJson)>>,
}

/// The accompaniment a guitar plays under its own tune.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FingerstyleJson {
    bars: Vec<i64>,
    beats: u8,
    #[serde(default = "division")]
    division: u8,
    key: KeyJson,
    #[serde(default)]
    chords: Option<Vec<(i64, ChordJson)>>,
}

/// The harmony that ornaments go with.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HarmonyJson {
    key: KeyJson,
    #[serde(default)]
    chords: Option<Vec<(i64, ChordJson)>>,
}

/// Why a hand could not be written, and which.
#[derive(Debug)]
pub(crate) struct HandFailure {
    pub(crate) hand: &'static str,
    pub(crate) error: HandError,
}

impl fmt::Display for HandFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.hand, self.error)
    }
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
    signature: Option<i8>,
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

/// How a guitar strums a tune.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StrummingJson {
    chords: Vec<(i64, ChordJson)>,
    #[serde(default)]
    from: i64,
    #[serde(default)]
    tuning: Option<TuningJson>,
    #[serde(default)]
    style: StrumStyleJson,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum StrumStyleJson {
    #[default]
    Folk,
    Jig,
    Calm,
    BassAndStrum,
    Rock,
    BossaNova,
    Habanera,
}

/// A chord to grip on a guitar.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GripJson {
    chord: ChordJson,
    #[serde(default)]
    tuning: Option<TuningJson>,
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
    OpenChords,
    Rising,
    StrongAndWeak,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RightFigureJson {
    SecondVoice,
    MovingVoice,
    Suspensions,
    LuteStyle,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyJson {
    #[serde(deserialize_with = "pitch_class")]
    tonic: u8,
    mode: ModeJson,
}

#[derive(Deserialize, Serialize, Clone, Copy)]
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
    #[serde(
        default,
        deserialize_with = "other_bass",
        skip_serializing_if = "Option::is_none"
    )]
    bass: Option<u8>,
}

#[derive(Deserialize, Serialize, Clone, Copy)]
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
    #[serde(rename = "sus2")]
    SuspendedSecond,
    #[serde(rename = "sus4")]
    SuspendedFourth,
    #[serde(rename = "add9")]
    AddedNinth,
    #[serde(rename = "aug")]
    Augmented,
    #[serde(rename = "dim7")]
    DiminishedSeventh,
    #[serde(rename = "9")]
    Ninth,
    #[serde(rename = "m9")]
    MinorNinth,
    #[serde(rename = "maj9")]
    MajorNinth,
}

fn other_bass<'de, D: Deserializer<'de>>(from: D) -> Result<Option<u8>, D::Error> {
    #[derive(Deserialize)]
    struct Class(#[serde(deserialize_with = "pitch_class")] u8);
    Ok(Option::<Class>::deserialize(from)?.map(|class| class.0))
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

/// Reads chords, one after another, from their JSON.
pub(crate) fn parse_chords(json: &str) -> Result<Vec<ChordJson>, serde_json::Error> {
    serde_json::from_str(json)
}

/// Reads how to strum a tune from its JSON.
pub(crate) fn parse_strumming(json: &str) -> Result<StrummingJson, serde_json::Error> {
    serde_json::from_str(json)
}

/// Reads a chord to grip from its JSON.
pub(crate) fn parse_grip(json: &str) -> Result<GripJson, serde_json::Error> {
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

/// Reads a guitar's accompaniment to write from its JSON.
pub(crate) fn parse_fingerstyle(json: &str) -> Result<FingerstyleJson, serde_json::Error> {
    serde_json::from_str(json)
}

/// The bars that start, and at last end, at `starts`.
fn bars(starts: &[i64], beats: u8, division: u8) -> Bars {
    Bars::new(starts.iter().copied().map(Micros).collect(), beats).division(division)
}

/// The chords given in `key`, or those found for `melody` in `bars`.
fn harmony(
    melody: &Track,
    bars: &Bars,
    key: &KeyJson,
    chords: Option<&[(i64, ChordJson)]>,
) -> Result<Harmony, HandError> {
    let key = key.read();
    let Some(chords) = chords else {
        return Ok(Harmony::new(key, track_chords(melody, bars, key)?));
    };
    let chords = chords
        .iter()
        .map(|(start, chord)| (Micros(*start), chord.read()));
    Ok(Harmony::new(key, chords.collect()))
}

impl ChordJson {
    pub(crate) fn read(&self) -> Chord {
        let chord = Chord::new(self.root, self.kind.into());
        self.bass.map_or(chord, |bass| chord.bass(bass))
    }
}

impl KeyJson {
    fn read(&self) -> Key {
        Key::new(self.tonic, self.mode.into())
    }
}

impl StrummingJson {
    /// The chords, each with its tick, and the rest.
    pub(crate) fn read(self) -> Result<(Vec<(i64, Chord)>, Strumming), ChiffError> {
        let chords = self
            .chords
            .iter()
            .map(|(tick, chord)| (*tick, chord.read()));
        let strumming = Strumming::default()
            .from(self.from)
            .style(self.style.into());
        Ok((chords.collect(), strumming.tuning(table(self.tuning)?)))
    }
}

impl GripJson {
    pub(crate) fn keys(self) -> Result<Vec<u8>, ChiffError> {
        Ok(grip(self.chord.read(), &table(self.tuning)?))
    }
}

impl TuneJson {
    pub(crate) fn strums(
        self,
        chords: &[(i64, Chord)],
        strumming: &Strumming,
    ) -> Result<Vec<Strum>, TuneError> {
        strums(&self.read(), chords, strumming)
    }

    /// Its chords, each with its start in ticks.
    pub(crate) fn chords(self, key: Key) -> Result<Vec<(i64, ChordJson)>, TuneError> {
        let chords = chiff::arrange::chords(&self.read(), key)?.into_iter();
        Ok(chords.map(|(tick, chord)| (tick, chord.into())).collect())
    }

    pub(crate) fn key(&self) -> Option<Key> {
        self.key.as_ref().map(KeyJson::read)
    }

    /// The one guessed, whatever its `key` is.
    pub(crate) fn guess_key(self) -> Result<Option<KeyJson>, TuneError> {
        Ok(chiff::arrange::key(&self.read())?.map(KeyJson::from))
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
        tune.signature = self.signature;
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

impl From<Key> for KeyJson {
    fn from(key: Key) -> KeyJson {
        let mode = match key.mode {
            Mode::Major => ModeJson::Major,
            Mode::Minor => ModeJson::Minor,
            Mode::Dorian => ModeJson::Dorian,
            other => unreachable!("chiff::arrange finds no {other:?}"),
        };
        KeyJson {
            tonic: key.tonic,
            mode,
        }
    }
}

impl From<Chord> for ChordJson {
    fn from(chord: Chord) -> ChordJson {
        let kind = match chord.kind {
            ChordKind::Major => ChordKindJson::Major,
            ChordKind::Minor => ChordKindJson::Minor,
            ChordKind::Seventh => ChordKindJson::Seventh,
            ChordKind::Diminished => ChordKindJson::Diminished,
            other => unreachable!("chiff::arrange finds no {other:?}"),
        };
        ChordJson {
            root: chord.root,
            kind,
            bass: chord.bass,
        }
    }
}

impl HarmonyJson {
    /// None where the notes of `melody` or its bars are refused: then no
    /// ornament is made up either.
    pub(super) fn of(&self, melody: &Track, bars: &Bars) -> Option<Harmony> {
        harmony(melody, bars, &self.key, self.chords.as_deref()).ok()
    }
}

impl FullerJson {
    /// `track` with the notes added after its events.
    pub(crate) fn play_with(self, track: Track) -> Result<Track, HandFailure> {
        let bars = bars(&self.bars, self.beats, self.division);
        let figure = match self.figure {
            None => match RightFigure::usual(&track.instrument) {
                RightFigure::Fuller { .. } => RightFigure::Fuller {
                    amount: self.amount,
                },
                usual => usual,
            },
            Some(RightFigureJson::SecondVoice) => RightFigure::SecondVoice,
            Some(RightFigureJson::MovingVoice) => RightFigure::MovingVoice,
            Some(RightFigureJson::Suspensions) => RightFigure::Suspensions,
            Some(RightFigureJson::LuteStyle) => RightFigure::LuteStyle,
        };
        harmony(&track, &bars, &self.key, self.chords.as_deref())
            .and_then(|harmony| right_hand(track, &bars, figure, &harmony))
            .map_err(|error| HandFailure {
                hand: "right_hand",
                error,
            })
    }
}

impl FingerstyleJson {
    /// `track` with the notes added after its events, and the harmony they have.
    pub(crate) fn play_with(self, track: Track) -> Result<(Track, Harmony), HandFailure> {
        let bars = bars(&self.bars, self.beats, self.division);
        harmony(&track, &bars, &self.key, self.chords.as_deref())
            .and_then(|harmony| Ok((fingerstyle(track, &bars, &harmony)?, harmony)))
            .map_err(|error| HandFailure {
                hand: "fingerstyle",
                error,
            })
    }
}

/// A left hand to write once its harmony is known.
pub(crate) struct Arranged {
    bars: Bars,
    figure: Option<FigureJson>,
    harmony: Harmony,
}

impl ArrangedJson {
    /// Whether the melody is left out of the track it is played under.
    pub(crate) fn is_alone(&self) -> bool {
        self.alone
    }

    /// The left hand for `melody`, to which notes may be added before it.
    pub(crate) fn harmonize(self, melody: &Track) -> Result<Arranged, HandFailure> {
        let bars = bars(&self.bars, self.beats, self.division);
        let harmony = harmony(melody, &bars, &self.key, self.chords.as_deref());
        Ok(Arranged {
            harmony: harmony.map_err(of_left_hand)?,
            bars,
            figure: self.figure,
        })
    }
}

fn of_left_hand(error: HandError) -> HandFailure {
    HandFailure {
        hand: "left_hand",
        error,
    }
}

impl Arranged {
    pub(super) fn harmony(&self) -> &Harmony {
        &self.harmony
    }

    /// `track` with the left hand added after its events.
    pub(crate) fn play_under(self, track: Track) -> Result<Track, HandFailure> {
        let figure = match self.figure {
            None => Figure::usual(&track.instrument),
            Some(FigureJson::Broken) => Figure::Broken,
            Some(FigureJson::BassAndChords) => Figure::BassAndChords,
            Some(FigureJson::Held) => Figure::Held,
            Some(FigureJson::Hymn) => Figure::Hymn,
            Some(FigureJson::MovingBass) => Figure::MovingBass,
            Some(FigureJson::OpenFifths) => Figure::OpenFifths,
            Some(FigureJson::OpenChords) => Figure::OpenChords,
            Some(FigureJson::Rising) => Figure::Rising,
            Some(FigureJson::StrongAndWeak) => Figure::StrongAndWeak,
        };
        left_hand(track, &self.bars, figure, &self.harmony).map_err(of_left_hand)
    }
}

impl From<StrumStyleJson> for StrumStyle {
    fn from(json: StrumStyleJson) -> StrumStyle {
        match json {
            StrumStyleJson::Folk => StrumStyle::Folk,
            StrumStyleJson::Jig => StrumStyle::Jig,
            StrumStyleJson::Calm => StrumStyle::Calm,
            StrumStyleJson::BassAndStrum => StrumStyle::BassAndStrum,
            StrumStyleJson::Rock => StrumStyle::Rock,
            StrumStyleJson::BossaNova => StrumStyle::BossaNova,
            StrumStyleJson::Habanera => StrumStyle::Habanera,
        }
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
            ChordKindJson::SuspendedSecond => ChordKind::SuspendedSecond,
            ChordKindJson::SuspendedFourth => ChordKind::SuspendedFourth,
            ChordKindJson::AddedNinth => ChordKind::AddedNinth,
            ChordKindJson::Augmented => ChordKind::Augmented,
            ChordKindJson::DiminishedSeventh => ChordKind::DiminishedSeventh,
            ChordKindJson::Ninth => ChordKind::Ninth,
            ChordKindJson::MinorNinth => ChordKind::MinorNinth,
            ChordKindJson::MajorNinth => ChordKind::MajorNinth,
        }
    }
}
