//! The sounds of a request: notes, chords and hits.

use chiff::{
    Accent, Chord, Direction, Hit, Join, Micros, Note, OnBeat, Onset, PalmMute, PianoPedal, Sound,
    Spread, Strength, Swell,
};
use serde::Deserialize;

use super::{InstrumentJson, ReadError, narrow};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SoundJson {
    Note(NoteJson),
    Chord(ChordJson),
    Hit(HitJson),
    Release(NoteJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NoteJson {
    instrument: InstrumentJson,
    hz: f64,
    length: i64,
    #[serde(default)]
    seed: u64,
    #[serde(default)]
    onset: OnsetJson,
    #[serde(default)]
    key: Option<i64>,
    #[serde(default)]
    emphasis: f64,
    /// In per cent.
    #[serde(default)]
    palm_mute: u8,
    /// Per cent open.
    #[serde(default = "super::open")]
    swell: u8,
    #[serde(default)]
    pedal: PedalJson,
    /// Undocumented, outside the promises of the interface: renders only
    /// the start of a flute's or a clarinet's note, as Tontreffer caches
    /// it (`chiff::Renderer::__render_start`).
    #[serde(default)]
    pub(super) start_only: bool,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub(super) enum OnsetJson {
    #[default]
    Natural,
    Tongued {
        attack_fraction: f64,
    },
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub(super) enum JoinJson {
    #[default]
    Auto,
    Slur,
    Onset(OnsetJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChordJson {
    instrument: InstrumentJson,
    hz: Vec<f64>,
    length: i64,
    #[serde(default)]
    accent: Option<AccentJson>,
    #[serde(default)]
    direction: DirectionJson,
    #[serde(default)]
    spread: SpreadJson,
    #[serde(default)]
    seed: u64,
    #[serde(default)]
    emphasis: Vec<f64>,
    /// In per cent.
    #[serde(default)]
    palm_mute: u8,
    /// Per cent open.
    #[serde(default = "super::open")]
    swell: u8,
    #[serde(default)]
    pedal: PedalJson,
}

/// How far down the piano's pedal is, in per cent: for now 0, up, or 100, down.
#[derive(Deserialize, Default, Clone, Copy)]
#[serde(try_from = "u8")]
pub(super) struct PedalJson(pub(super) PianoPedal);

impl TryFrom<u8> for PedalJson {
    type Error = &'static str;

    fn try_from(percent: u8) -> Result<PedalJson, &'static str> {
        match percent {
            0 => Ok(PedalJson(PianoPedal::UP)),
            100 => Ok(PedalJson(PianoPedal::DOWN)),
            _ => Err("a pedal is 0, up, or 100, down"),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HitJson {
    instrument: InstrumentJson,
    #[serde(default)]
    strength: StrengthJson,
    #[serde(default)]
    seed: u64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub(super) enum StrengthJson {
    #[default]
    Plain,
    Accented,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AccentJson {
    pub(super) index: usize,
    pub(super) boost_db: f64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub(super) enum DirectionJson {
    #[default]
    Rising,
    Falling,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub(super) enum SpreadJson {
    #[default]
    Natural,
    Offsets(Vec<i64>),
}

impl NoteJson {
    fn read(self) -> Result<Note, ReadError> {
        let mut note = Note::new(self.instrument.into(), self.hz, Micros(self.length))
            .seed(self.seed)
            .onset(self.onset.into())
            .emphasis(self.emphasis)
            .palm_mute(PalmMute::percent(self.palm_mute))
            .swell(Swell::percent(self.swell))
            .pedal(self.pedal.0);
        note.key = narrow(self.key, None)?;
        Ok(note)
    }
}

impl TryFrom<SoundJson> for Sound {
    type Error = ReadError;

    fn try_from(sound: SoundJson) -> Result<Sound, ReadError> {
        Ok(match sound {
            SoundJson::Note(json) => Sound::Note(json.read()?),
            SoundJson::Release(json) => Sound::Release(json.read()?),
            SoundJson::Chord(chord) => {
                let mut built = Chord::new(chord.instrument.into(), chord.hz, Micros(chord.length))
                    .direction(chord.direction.into())
                    .spread(chord.spread.into())
                    .emphasis(chord.emphasis)
                    .palm_mute(PalmMute::percent(chord.palm_mute))
                    .swell(Swell::percent(chord.swell))
                    .pedal(chord.pedal.0)
                    .seed(chord.seed);
                if let Some(accent) = chord.accent {
                    built = built.accent(Accent::new(accent.index, accent.boost_db));
                }
                Sound::Chord(built)
            }
            SoundJson::Hit(hit) => Sound::Hit(
                Hit::new(hit.instrument.into())
                    .strength(hit.strength.into())
                    .seed(hit.seed),
            ),
        })
    }
}

impl From<OnsetJson> for Onset {
    fn from(onset: OnsetJson) -> Onset {
        match onset {
            OnsetJson::Natural => Onset::Natural,
            OnsetJson::Tongued { attack_fraction } => Onset::Tongued { attack_fraction },
        }
    }
}

impl From<JoinJson> for Join {
    fn from(join: JoinJson) -> Join {
        match join {
            JoinJson::Auto => Join::Auto,
            JoinJson::Slur => Join::Slur,
            JoinJson::Onset(onset) => Join::Onset(onset.into()),
        }
    }
}

impl From<StrengthJson> for Strength {
    fn from(strength: StrengthJson) -> Strength {
        match strength {
            StrengthJson::Plain => Strength::Plain,
            StrengthJson::Accented => Strength::Accented,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub(super) enum OnBeatJson {
    #[default]
    Highest,
    First,
    Last,
}

impl From<OnBeatJson> for OnBeat {
    fn from(on_beat: OnBeatJson) -> OnBeat {
        match on_beat {
            OnBeatJson::Highest => OnBeat::Highest,
            OnBeatJson::First => OnBeat::First,
            OnBeatJson::Last => OnBeat::Last,
        }
    }
}

impl From<DirectionJson> for Direction {
    fn from(direction: DirectionJson) -> Direction {
        match direction {
            DirectionJson::Rising => Direction::Rising,
            DirectionJson::Falling => Direction::Falling,
        }
    }
}

impl From<SpreadJson> for Spread {
    fn from(spread: SpreadJson) -> Spread {
        match spread {
            SpreadJson::Natural => Spread::Natural,
            SpreadJson::Offsets(offsets) => {
                Spread::Offsets(offsets.into_iter().map(Micros).collect())
            }
        }
    }
}
