//! The sounds of a request: notes, runs, chords and hits.

use chiff::{
    Accent, Chord, Direction, Hit, Join, Micros, Note, OnBeat, Onset, PalmMute, Phone, Run, Sound,
    Spread, Step, Strength,
};
use serde::Deserialize;

use super::{InstrumentJson, PhoneJson, ReadError, narrow};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SoundJson {
    Note(NoteJson),
    Run(RunJson),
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RunJson {
    instrument: InstrumentJson,
    steps: Vec<StepJson>,
    #[serde(default)]
    seed: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum StepJson {
    Note(StepNoteJson),
    Rest(i64),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepNoteJson {
    hz: f64,
    length: i64,
    #[serde(default)]
    join: JoinJson,
    #[serde(default)]
    phone: Option<PhoneJson>,
    #[serde(default)]
    key: Option<i64>,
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
            .palm_mute(PalmMute::percent(self.palm_mute));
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
            SoundJson::Run(run) => Sound::Run(
                Run::new(
                    run.instrument.into(),
                    run.steps
                        .into_iter()
                        .enumerate()
                        .map(|(at, step)| step.read(at))
                        .collect::<Result<_, _>>()?,
                )
                .seed(run.seed),
            ),
            SoundJson::Chord(chord) => {
                let mut built = Chord::new(chord.instrument.into(), chord.hz, Micros(chord.length))
                    .direction(chord.direction.into())
                    .spread(chord.spread.into())
                    .emphasis(chord.emphasis)
                    .palm_mute(PalmMute::percent(chord.palm_mute))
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

impl StepJson {
    fn read(self, at: usize) -> Result<Step, ReadError> {
        Ok(match self {
            StepJson::Note(note) => {
                let step = match note.phone {
                    Some(phone) => Step::sung(
                        note.hz,
                        Micros(note.length),
                        note.join.into(),
                        Phone::from(phone),
                    ),
                    None => Step::joined(note.hz, Micros(note.length), note.join.into()),
                };
                match narrow(note.key, Some(at))? {
                    Some(key) => step.key(key),
                    None => step,
                }
            }
            StepJson::Rest(length) => Step::rest(Micros(length)),
        })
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
