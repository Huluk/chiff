//! The sound requested through an interface, read from JSON in the shape
//! doc/c-interface.md gives; keep the two in step (a test reads the
//! examples there).
//!
//! The JSON follows the Rust types of `chiff` in serde's externally
//! tagged representation, every name in snake_case: `{"note": {..}}`,
//! unit variants as strings, lengths and offsets in whole microseconds.
//! Fields a constructor takes are required; fields a setter sets may be
//! left out and take the setter's default. Unknown fields are refused.

use chiff::{
    Accent, Chord, Clarinet, ClarinetKind, ClarinetSound, Claves, Direction, Flute, FluteKind,
    FluteSound, Guitar, GuitarAttack, GuitarKind, Harp, HarpKind, Harpsichord,
    HarpsichordRegistration, HarpsichordStop, Hit, Instrument, Join, Metronome, Micros, Note,
    Onset, Organ, OrganStop, OrganTouch, Phone, Piano, PianoKind, PianoPedal, PlainTone,
    Registration, Run, Singer, Sound, Spread, Step, Strength, Voice, VoiceBlend, VoiceType, Vowel,
    VowelFormants, VowelSet,
};
use serde::{Deserialize, Deserializer};
use std::fmt;

use arrange::HandFailure;

pub(crate) mod arrange;
pub(crate) mod track;

/// A sound to render; with `start_only`, a note of which only the start
/// is rendered.
#[derive(Debug)]
pub struct Request {
    pub sound: Sound,
    pub(crate) start_only: bool,
}

/// Why a request could not be read: JSON not of its shape, a key
/// outside 0..=127, of a note (`None`) or of a run's step at `at`, or a hand
/// that cannot be written.
#[derive(Debug)]
pub(crate) enum ReadError {
    Json(serde_json::Error),
    Key { key: i64, at: Option<usize> },
    Hand(HandFailure),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Json(error) => error.fmt(f),
            ReadError::Key { key, at: None } => {
                write!(f, "key {key} outside 0..=127 or not tuned")
            }
            ReadError::Key { key, at: Some(at) } => {
                write!(f, "key {key} outside 0..=127 or not tuned at {at}")
            }
            ReadError::Hand(error) => error.fmt(f),
        }
    }
}

/// Reads a sound from its JSON request.
pub(crate) fn parse(json: &str) -> Result<Request, ReadError> {
    let sound = serde_json::from_str::<SoundJson>(json).map_err(ReadError::Json)?;
    let start_only = matches!(&sound, SoundJson::Note(note) if note.start_only);
    Ok(Request {
        sound: sound.try_into()?,
        start_only,
    })
}

/// Reads an instrument alone.
pub(crate) fn instrument(json: serde_json::Value) -> Result<Instrument, serde_json::Error> {
    serde_json::from_value::<InstrumentJson>(json).map(Instrument::from)
}

fn narrow(key: Option<i64>, at: Option<usize>) -> Result<Option<u8>, ReadError> {
    key.map(|key| {
        u8::try_from(key)
            .ok()
            .filter(|key| *key <= 127)
            .ok_or(ReadError::Key { key, at })
    })
    .transpose()
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum SoundJson {
    Note(NoteJson),
    Run(RunJson),
    Chord(ChordJson),
    Hit(HitJson),
    Release(NoteJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteJson {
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
    /// Undocumented, outside the promises of the interface: renders only
    /// the start of a flute's or a clarinet's note, as Tontreffer caches
    /// it (`chiff::Renderer::__render_start`).
    #[serde(default)]
    start_only: bool,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
enum OnsetJson {
    #[default]
    Natural,
    Tongued {
        attack_fraction: f64,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunJson {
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
enum JoinJson {
    #[default]
    Auto,
    Slur,
    Onset(OnsetJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChordJson {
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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HitJson {
    instrument: InstrumentJson,
    #[serde(default)]
    strength: StrengthJson,
    #[serde(default)]
    seed: u64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum StrengthJson {
    #[default]
    Plain,
    Accented,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccentJson {
    index: usize,
    boost_db: f64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum DirectionJson {
    #[default]
    Rising,
    Falling,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum SpreadJson {
    #[default]
    Natural,
    Offsets(Vec<i64>),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum InstrumentJson {
    PlainTone(Empty),
    Piano(PianoJson),
    Harp(HarpJson),
    Harpsichord(HarpsichordJson),
    Guitar(GuitarJson),
    Flute(FluteJson),
    Clarinet(ClarinetJson),
    Organ(OrganJson),
    Claves(Empty),
    Metronome(Empty),
    Voice(Box<VoiceJson>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HarpJson {
    #[serde(default)]
    kind: HarpKindJson,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum HarpKindJson {
    #[default]
    Concert,
    Folk,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PianoJson {
    #[serde(default)]
    kind: PianoKindJson,
    #[serde(default)]
    pedal: PianoPedalJson,
}

/// A harpsichord as JSON: the stops drawn, by default those of
/// `HarpsichordRegistration::FULL`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HarpsichordJson {
    #[serde(default)]
    registration: HarpsichordRegistrationJson,
}

#[derive(Deserialize)]
struct HarpsichordRegistrationJson(Vec<HarpsichordStopJson>);

impl Default for HarpsichordRegistrationJson {
    fn default() -> HarpsichordRegistrationJson {
        HarpsichordRegistrationJson(vec![
            HarpsichordStopJson::Back8,
            HarpsichordStopJson::Front8,
            HarpsichordStopJson::Choir4,
        ])
    }
}

#[derive(Deserialize, Clone, Copy)]
enum HarpsichordStopJson {
    #[serde(rename = "back_8")]
    Back8,
    #[serde(rename = "front_8")]
    Front8,
    #[serde(rename = "choir_4")]
    Choir4,
    #[serde(rename = "lute_8")]
    Lute8,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum PianoKindJson {
    #[default]
    Grand,
    Upright,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum PianoPedalJson {
    #[default]
    Up,
    Down,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FluteJson {
    #[serde(default)]
    sound: FluteSoundJson,
    #[serde(default = "full_vibrato")]
    vibrato: f64,
}

fn full_vibrato() -> f64 {
    Flute::default().vibrato
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClarinetJson {
    #[serde(default)]
    sound: ClarinetSoundJson,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum ClarinetSoundJson {
    #[default]
    Blend,
    Only(ClarinetKindJson),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ClarinetKindJson {
    Bass,
    BFlat,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum FluteSoundJson {
    #[default]
    Blend,
    Only(FluteKindJson),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FluteKindJson {
    Bass,
    Alto,
    Concert,
    Piccolo,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrganJson {
    #[serde(default)]
    registration: RegistrationJson,
    #[serde(default)]
    touch: OrganTouchJson,
}

#[derive(Deserialize)]
struct RegistrationJson(Vec<OrganStopJson>);

impl Default for RegistrationJson {
    fn default() -> RegistrationJson {
        RegistrationJson(vec![OrganStopJson::Principal8, OrganStopJson::Octave4])
    }
}

#[derive(Deserialize, Clone, Copy)]
enum OrganStopJson {
    #[serde(rename = "gedackt_8")]
    Gedackt8,
    #[serde(rename = "principal_8")]
    Principal8,
    #[serde(rename = "octave_4")]
    Octave4,
    #[serde(rename = "quint_2_2_3")]
    Quint2_2_3,
    #[serde(rename = "superoctave_2")]
    Superoctave2,
    #[serde(rename = "mixture_iv")]
    MixtureIV,
    #[serde(rename = "trumpet_8")]
    Trumpet8,
    #[serde(rename = "oboe_8")]
    Oboe8,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum OrganTouchJson {
    #[default]
    Legato,
    Detached,
    Articulated,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuitarJson {
    #[serde(default)]
    kind: GuitarKindJson,
    #[serde(default)]
    attack: Option<GuitarAttackJson>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum GuitarKindJson {
    ArchTop,
    #[default]
    FlatTop,
    Classical,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum GuitarAttackJson {
    Pick,
    Finger,
}

/// Reads a field that may be left out, taking the Rust default, but is
/// refused as `null`: the field has no "none".
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(field: D) -> Result<Option<T>, D::Error> {
    T::deserialize(field).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VoiceJson {
    singer: SingerJson,
    #[serde(default, deserialize_with = "given")]
    phone: Option<PhoneJson>,
    #[serde(default, deserialize_with = "given")]
    vowel_set: Option<VowelSetJson>,
    #[serde(default, deserialize_with = "given")]
    vibrato: Option<f64>,
    #[serde(default, deserialize_with = "given")]
    blend: Option<VoiceBlendJson>,
    #[serde(default)]
    approach_for: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SingerJson {
    base: SingerBaseJson,
    #[serde(default, deserialize_with = "given")]
    persona: Option<u64>,
    #[serde(default, deserialize_with = "given")]
    formant_scale: Option<f64>,
    #[serde(default, deserialize_with = "given")]
    f2_scale: Option<f64>,
    #[serde(default, deserialize_with = "given")]
    tilt_db: Option<f64>,
    #[serde(default, deserialize_with = "given")]
    breath: Option<f64>,
    #[serde(default, deserialize_with = "given")]
    vibrato_rate: Option<f64>,
    #[serde(default, deserialize_with = "given")]
    vibrato_depth: Option<f64>,
    #[serde(default, deserialize_with = "given")]
    attack: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum SingerBaseJson {
    Male,
    Female,
    Bass,
    Baritone,
    Tenor,
    Alto,
    Mezzo,
    Soprano,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum PhoneJson {
    Vowel(VowelJson),
    Hum,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum VowelJson {
    A,
    E,
    I,
    O,
    U,
    Formants(FormantsJson),
}

#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct FormantsJson {
    f1: f64,
    f2: f64,
    #[serde(default)]
    f3: Option<f64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum VowelSetJson {
    Classical,
    Contemporary,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum VoiceBlendJson {
    Alone,
    Lead,
    Among,
}

impl NoteJson {
    fn read(self) -> Result<Note, ReadError> {
        let mut note = Note::new(self.instrument.into(), self.hz, Micros(self.length))
            .seed(self.seed)
            .onset(self.onset.into())
            .emphasis(self.emphasis);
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

impl From<InstrumentJson> for Instrument {
    fn from(instrument: InstrumentJson) -> Instrument {
        match instrument {
            InstrumentJson::PlainTone(Empty {}) => Instrument::PlainTone(PlainTone::default()),
            InstrumentJson::Piano(piano) => {
                let kind = match piano.kind {
                    PianoKindJson::Grand => PianoKind::Grand,
                    PianoKindJson::Upright => PianoKind::Upright,
                };
                let pedal = match piano.pedal {
                    PianoPedalJson::Up => PianoPedal::Up,
                    PianoPedalJson::Down => PianoPedal::Down,
                };
                Instrument::Piano(Piano::default().kind(kind).pedal(pedal))
            }
            InstrumentJson::Harp(harp) => Instrument::Harp(Harp::default().kind(match harp.kind {
                HarpKindJson::Concert => HarpKind::Concert,
                HarpKindJson::Folk => HarpKind::Folk,
            })),
            InstrumentJson::Harpsichord(harpsichord) => {
                let stops = harpsichord.registration.0.iter();
                let stops: Vec<HarpsichordStop> = stops
                    .map(|&stop| match stop {
                        HarpsichordStopJson::Back8 => HarpsichordStop::Back8,
                        HarpsichordStopJson::Front8 => HarpsichordStop::Front8,
                        HarpsichordStopJson::Choir4 => HarpsichordStop::Choir4,
                        HarpsichordStopJson::Lute8 => HarpsichordStop::Lute8,
                    })
                    .collect();
                let registration = HarpsichordRegistration::new(&stops);
                Instrument::Harpsichord(Harpsichord::default().registration(registration))
            }
            InstrumentJson::Guitar(guitar) => {
                let mut built = Guitar::default().kind(match guitar.kind {
                    GuitarKindJson::ArchTop => GuitarKind::ArchTop,
                    GuitarKindJson::FlatTop => GuitarKind::FlatTop,
                    GuitarKindJson::Classical => GuitarKind::Classical,
                });
                if let Some(attack) = guitar.attack {
                    built = built.attack(match attack {
                        GuitarAttackJson::Pick => GuitarAttack::Pick,
                        GuitarAttackJson::Finger => GuitarAttack::Finger,
                    });
                }
                Instrument::Guitar(built)
            }
            InstrumentJson::Flute(flute) => {
                let sound = match flute.sound {
                    FluteSoundJson::Blend => FluteSound::Blend,
                    FluteSoundJson::Only(kind) => FluteSound::Only(match kind {
                        FluteKindJson::Bass => FluteKind::Bass,
                        FluteKindJson::Alto => FluteKind::Alto,
                        FluteKindJson::Concert => FluteKind::Concert,
                        FluteKindJson::Piccolo => FluteKind::Piccolo,
                    }),
                };
                Instrument::Flute(Flute::default().sound(sound).vibrato(flute.vibrato))
            }
            InstrumentJson::Clarinet(clarinet) => {
                let sound = match clarinet.sound {
                    ClarinetSoundJson::Blend => ClarinetSound::Blend,
                    ClarinetSoundJson::Only(kind) => ClarinetSound::Only(match kind {
                        ClarinetKindJson::Bass => ClarinetKind::Bass,
                        ClarinetKindJson::BFlat => ClarinetKind::BFlat,
                    }),
                };
                Instrument::Clarinet(Clarinet::default().sound(sound))
            }
            InstrumentJson::Organ(organ) => {
                let stops: Vec<OrganStop> = organ
                    .registration
                    .0
                    .iter()
                    .map(|&stop| match stop {
                        OrganStopJson::Gedackt8 => OrganStop::Gedackt8,
                        OrganStopJson::Principal8 => OrganStop::Principal8,
                        OrganStopJson::Octave4 => OrganStop::Octave4,
                        OrganStopJson::Quint2_2_3 => OrganStop::Quint2_2_3,
                        OrganStopJson::Superoctave2 => OrganStop::Superoctave2,
                        OrganStopJson::MixtureIV => OrganStop::MixtureIV,
                        OrganStopJson::Trumpet8 => OrganStop::Trumpet8,
                        OrganStopJson::Oboe8 => OrganStop::Oboe8,
                    })
                    .collect();
                Instrument::Organ(
                    Organ::default()
                        .registration(Registration::new(&stops))
                        .touch(match organ.touch {
                            OrganTouchJson::Legato => OrganTouch::Legato,
                            OrganTouchJson::Detached => OrganTouch::Detached,
                            OrganTouchJson::Articulated => OrganTouch::Articulated,
                        }),
                )
            }
            InstrumentJson::Claves(Empty {}) => Instrument::Claves(Claves::default()),
            InstrumentJson::Metronome(Empty {}) => Instrument::Metronome(Metronome::default()),
            InstrumentJson::Voice(voice) => Instrument::Voice((*voice).into()),
        }
    }
}

impl From<VoiceJson> for Voice {
    fn from(json: VoiceJson) -> Voice {
        let mut voice = Voice::new(json.singer.into());
        if let Some(phone) = json.phone {
            voice.phone = phone.into();
        }
        if let Some(vowel_set) = json.vowel_set {
            voice.vowel_set = match vowel_set {
                VowelSetJson::Classical => VowelSet::Classical,
                VowelSetJson::Contemporary => VowelSet::Contemporary,
            };
        }
        if let Some(vibrato) = json.vibrato {
            voice.vibrato = vibrato;
        }
        if let Some(blend) = json.blend {
            voice.blend = match blend {
                VoiceBlendJson::Alone => VoiceBlend::Alone,
                VoiceBlendJson::Lead => VoiceBlend::Lead,
                VoiceBlendJson::Among => VoiceBlend::Among,
            };
        }
        voice.approach_for = json.approach_for.map(Micros);
        voice
    }
}

impl From<SingerJson> for Singer {
    fn from(json: SingerJson) -> Singer {
        let mut singer = match json.base {
            SingerBaseJson::Male => Singer::male(),
            SingerBaseJson::Female => Singer::female(),
            SingerBaseJson::Bass => VoiceType::Bass.singer(),
            SingerBaseJson::Baritone => VoiceType::Baritone.singer(),
            SingerBaseJson::Tenor => VoiceType::Tenor.singer(),
            SingerBaseJson::Alto => VoiceType::Alto.singer(),
            SingerBaseJson::Mezzo => VoiceType::Mezzo.singer(),
            SingerBaseJson::Soprano => VoiceType::Soprano.singer(),
        };
        if let Some(seed) = json.persona {
            singer = singer.persona(seed);
        }
        let fields = [
            (json.formant_scale, &mut singer.formant_scale),
            (json.f2_scale, &mut singer.f2_scale),
            (json.tilt_db, &mut singer.tilt_db),
            (json.breath, &mut singer.breath),
            (json.vibrato_rate, &mut singer.vibrato_rate),
            (json.vibrato_depth, &mut singer.vibrato_depth),
        ];
        for (given, field) in fields {
            if let Some(value) = given {
                *field = value;
            }
        }
        if let Some(attack) = json.attack {
            singer.attack = Micros(attack);
        }
        singer
    }
}

impl From<PhoneJson> for Phone {
    fn from(phone: PhoneJson) -> Phone {
        match phone {
            PhoneJson::Hum => Phone::Hum,
            PhoneJson::Vowel(vowel) => Phone::Vowel(match vowel {
                VowelJson::A => Vowel::A,
                VowelJson::E => Vowel::E,
                VowelJson::I => Vowel::I,
                VowelJson::O => Vowel::O,
                VowelJson::U => Vowel::U,
                VowelJson::Formants(formants) => {
                    let mut built = VowelFormants::new(formants.f1, formants.f2);
                    built.f3 = formants.f3;
                    Vowel::Formants(built)
                }
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sound of a request; `start_only` is checked in `lib.rs`.
    fn parse(json: &str) -> Result<Sound, ReadError> {
        super::parse(json).map(|request| request.sound)
    }

    #[test]
    fn reads_every_field_and_the_setters_defaults() {
        let cases = [
            (
                r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440.5, "length": 250000}}"#,
                Sound::Note(Note::new(
                    Instrument::PlainTone(PlainTone::default()),
                    440.5,
                    Micros(250_000),
                )),
            ),
            (
                r#"{"note": {"instrument": {"flute": {"sound": {"only": "alto"}}}, "hz": 0.1,
                    "length": 1, "seed": 18446744073709551615,
                    "onset": {"tongued": {"attack_fraction": 0.3}}, "key": 79}}"#,
                Sound::Note(
                    Note::new(
                        Instrument::Flute(
                            Flute::default().sound(FluteSound::Only(FluteKind::Alto)),
                        ),
                        0.1,
                        Micros(1),
                    )
                    .seed(u64::MAX)
                    .onset(Onset::Tongued {
                        attack_fraction: 0.3,
                    })
                    .key(79),
                ),
            ),
            (
                r#"{"run": {"instrument": {"clarinet": {}}, "seed": 7, "steps": [
                    {"note": {"hz": 220, "length": 100000}},
                    {"rest": 20000},
                    {"note": {"hz": 330, "length": 100000, "join": "slur", "key": 127}},
                    {"note": {"hz": 440, "length": 100000,
                              "join": {"onset": "natural"}}}]}}"#,
                Sound::Run(
                    Run::new(
                        Instrument::Clarinet(Clarinet::default()),
                        vec![
                            Step::note(220.0, Micros(100_000)),
                            Step::rest(Micros(20_000)),
                            Step::joined(330.0, Micros(100_000), Join::Slur).key(127),
                            Step::joined(440.0, Micros(100_000), Join::Onset(Onset::Natural)),
                        ],
                    )
                    .seed(7),
                ),
            ),
            (
                r#"{"chord": {"instrument": {"guitar": {"kind": "classical",
                    "attack": "pick"}}, "hz": [110, 220], "length": 2000000,
                    "accent": {"index": 1, "boost_db": 3.5}, "direction": "falling",
                    "spread": {"offsets": [10000, 0]}, "emphasis": [-0.25, 1], "seed": 3}}"#,
                Sound::Chord(
                    Chord::new(
                        Instrument::Guitar(
                            Guitar::default()
                                .kind(GuitarKind::Classical)
                                .attack(GuitarAttack::Pick),
                        ),
                        vec![110.0, 220.0],
                        Micros(2_000_000),
                    )
                    .accent(Accent::new(1, 3.5))
                    .direction(Direction::Falling)
                    .spread(Spread::Offsets(vec![Micros(10_000), Micros(0)]))
                    .emphasis(vec![-0.25, 1.0])
                    .seed(3),
                ),
            ),
            (
                r#"{"note": {"instrument": {"harp": {}}, "hz": 440, "length": 1,
                    "emphasis": 0.75}}"#,
                Sound::Note(
                    Note::new(Instrument::Harp(Harp::default()), 440.0, Micros(1)).emphasis(0.75),
                ),
            ),
            (
                r#"{"hit": {"instrument": {"claves": {}}, "strength": "accented",
                    "seed": 3}}"#,
                Sound::Hit(
                    Hit::new(Instrument::Claves(Claves::default()))
                        .strength(Strength::Accented)
                        .seed(3),
                ),
            ),
            (
                r#"{"hit": {"instrument": {"claves": {}}, "strength": "plain"}}"#,
                Sound::Hit(
                    Hit::new(Instrument::Claves(Claves::default())).strength(Strength::Plain),
                ),
            ),
            (
                r#"{"hit": {"instrument": {"metronome": {}}}}"#,
                Sound::Hit(Hit::new(Instrument::Metronome(Metronome::default()))),
            ),
            (
                r#"{"chord": {"instrument": {"harp": {}}, "hz": [], "length": 5}}"#,
                Sound::Chord(Chord::new(
                    Instrument::Harp(Harp::default()),
                    vec![],
                    Micros(5),
                )),
            ),
        ];
        for (json, sound) in cases {
            assert_eq!(parse(json).unwrap(), sound, "{json}");
        }
    }

    #[test]
    fn reads_the_other_variants_and_explicit_nulls() {
        let note = |instrument| Sound::Note(Note::new(instrument, 440.0, Micros(1)));
        let cases = [
            (
                r#"{"note": {"instrument": {"piano": {}}, "hz": 440, "length": 1,
                    "onset": "natural"}}"#,
                note(Instrument::Piano(Piano::default())),
            ),
            (
                r#"{"note": {"instrument": {"piano": {"kind": "upright", "pedal": "down"}},
                    "hz": 440, "length": 1}}"#,
                note(Instrument::Piano(
                    Piano::default()
                        .kind(PianoKind::Upright)
                        .pedal(PianoPedal::Down),
                )),
            ),
            (
                r#"{"note": {"instrument": {"harp": {"kind": "folk"}}, "hz": 440, "length": 1}}"#,
                note(Instrument::Harp(Harp::default().kind(HarpKind::Folk))),
            ),
            (
                r#"{"note": {"instrument": {"harpsichord": {}}, "hz": 440, "length": 1}}"#,
                note(Instrument::Harpsichord(Harpsichord::default())),
            ),
            (
                r#"{"note": {"instrument": {"harpsichord": {"registration":
                    ["lute_8", "back_8", "front_8", "choir_4", "lute_8"]}}, "hz": 440, "length": 1}}"#,
                note(Instrument::Harpsichord(
                    Harpsichord::default()
                        .registration(HarpsichordRegistration::new(HarpsichordStop::ALL)),
                )),
            ),
            (
                r#"{"note": {"instrument": {"harpsichord": {"registration": []}},
                    "hz": 440, "length": 1}}"#,
                note(Instrument::Harpsichord(
                    Harpsichord::default().registration(HarpsichordRegistration::new(&[])),
                )),
            ),
            (
                r#"{"note": {"instrument": {"flute": {}}, "hz": 440, "length": 1}}"#,
                note(Instrument::Flute(Flute::default())),
            ),
            (
                r#"{"run": {"instrument": {"flute": {"sound": "blend"}}, "steps": [
                    {"note": {"hz": 440, "length": 1,
                    "join": {"onset": {"tongued": {"attack_fraction": 0.5}}}}}]}}"#,
                Sound::Run(Run::new(
                    Instrument::Flute(Flute::default()),
                    vec![Step::joined(
                        440.0,
                        Micros(1),
                        Join::Onset(Onset::Tongued {
                            attack_fraction: 0.5,
                        }),
                    )],
                )),
            ),
            (
                r#"{"chord": {"instrument": {"guitar": {"kind": "arch_top",
                    "attack": "finger"}}, "hz": [440], "length": 1, "accent": null,
                    "direction": "rising", "spread": "natural"}}"#,
                Sound::Chord(Chord::new(
                    Instrument::Guitar(
                        Guitar::default()
                            .kind(GuitarKind::ArchTop)
                            .attack(GuitarAttack::Finger),
                    ),
                    vec![440.0],
                    Micros(1),
                )),
            ),
            (
                r#"{"chord": {"instrument": {"guitar": {"attack": null}}, "hz": [440],
                    "length": 1}}"#,
                Sound::Chord(Chord::new(
                    Instrument::Guitar(Guitar::default()),
                    vec![440.0],
                    Micros(1),
                )),
            ),
        ];
        for (json, sound) in cases {
            assert_eq!(parse(json).unwrap(), sound, "{json}");
        }
        for (number, vibrato) in [("0", 0.0), ("0.25", 0.25), ("1", 1.0)] {
            let json = format!(
                r#"{{"note": {{"instrument": {{"flute": {{"vibrato": {number}}}}},
                    "hz": 440, "length": 1}}}}"#
            );
            assert_eq!(
                parse(&json).unwrap(),
                note(Instrument::Flute(Flute::default().vibrato(vibrato))),
                "{json}"
            );
        }
        for (name, kind) in [
            ("bass", ClarinetKind::Bass),
            ("b_flat", ClarinetKind::BFlat),
        ] {
            let json = format!(
                r#"{{"note": {{"instrument": {{"clarinet": {{"sound": {{"only": "{name}"}}}}}},
                    "hz": 440, "length": 1}}}}"#
            );
            let sound = ClarinetSound::Only(kind);
            assert_eq!(
                parse(&json).unwrap(),
                note(Instrument::Clarinet(Clarinet::default().sound(sound))),
                "{json}"
            );
        }
        for (name, kind) in [
            ("bass", FluteKind::Bass),
            ("concert", FluteKind::Concert),
            ("piccolo", FluteKind::Piccolo),
        ] {
            let json = format!(
                r#"{{"note": {{"instrument": {{"flute": {{"sound": {{"only": "{name}"}}}}}},
                    "hz": 440, "length": 1}}}}"#
            );
            assert_eq!(
                parse(&json).unwrap(),
                note(Instrument::Flute(
                    Flute::default().sound(FluteSound::Only(kind))
                )),
                "{json}"
            );
        }
    }

    #[test]
    fn reads_the_examples_of_the_c_interface_doc() {
        let doc = include_str!("../../../doc/c-interface.md");
        let (requests, _) = doc.split_once("\n## Sessions and tracks\n").unwrap();
        let examples: Vec<Sound> = requests
            .split("```json\n")
            .skip(1)
            .map(|block| parse(&block[..block.find("```").unwrap()]).unwrap())
            .collect();
        let expected = [
            Sound::Note(
                Note::new(
                    Instrument::Flute(
                        Flute::default()
                            .sound(FluteSound::Only(FluteKind::Alto))
                            .vibrato(0.5),
                    ),
                    440.0,
                    Micros(500_000),
                )
                .seed(7)
                .onset(Onset::Tongued {
                    attack_fraction: 0.5,
                }),
            ),
            Sound::Run(
                Run::new(
                    Instrument::Clarinet(Clarinet::default()),
                    vec![
                        Step::note(220.0, Micros(250_000)),
                        Step::joined(246.94, Micros(250_000), Join::Slur),
                        Step::rest(Micros(50_000)),
                        Step::joined(261.63, Micros(500_000), Join::Onset(Onset::Natural)),
                    ],
                )
                .seed(1),
            ),
            Sound::Chord(
                Chord::new(
                    Instrument::Guitar(
                        Guitar::default()
                            .kind(GuitarKind::Classical)
                            .attack(GuitarAttack::Finger),
                    ),
                    vec![98.0, 146.83, 196.0],
                    Micros(2_000_000),
                )
                .accent(Accent::new(2, 3.0))
                .direction(Direction::Falling)
                .spread(Spread::Offsets(vec![
                    Micros(40_000),
                    Micros(20_000),
                    Micros(0),
                ])),
            ),
            Sound::Run(
                Run::new(
                    Instrument::Voice(
                        Voice::new(Singer::female().breath(1.5))
                            .phone(Vowel::O)
                            .blend(VoiceBlend::Among),
                    ),
                    vec![
                        Step::note(392.0, Micros(400_000)),
                        Step::sung(440.0, Micros(600_000), Join::Auto, Vowel::A),
                    ],
                )
                .seed(69),
            ),
            Sound::Hit(
                Hit::new(Instrument::Claves(Claves::default())).strength(Strength::Accented),
            ),
        ];
        assert_eq!(examples, expected);
    }

    #[test]
    fn a_missing_flute_sound_or_vibrato_is_the_default_and_null_is_refused() {
        let flute = |sound: &str| {
            parse(&format!(
                r#"{{"note": {{"instrument": {{"flute": {{{sound}}}}}, "hz": 440,
                    "length": 1}}}}"#
            ))
        };
        assert_eq!(
            flute("").unwrap(),
            Sound::Note(Note::new(
                Instrument::Flute(Flute::default().sound(FluteSound::Blend).vibrato(1.0)),
                440.0,
                Micros(1)
            ))
        );
        assert!(flute(r#""sound": null"#).is_err());
        assert!(flute(r#""vibrato": null"#).is_err());
    }

    #[test]
    fn reads_an_organ_by_its_stops_and_touch() {
        let organ = |fields: &str| {
            let json = format!(
                r#"{{"note": {{"instrument": {{"organ": {{{fields}}}}}, "hz": 440,
                    "length": 1}}}}"#
            );
            match parse(&json).unwrap() {
                Sound::Note(note) => note.instrument,
                sound => panic!("{sound:?}"),
            }
        };
        assert_eq!(organ(""), Instrument::Organ(Organ::default()));
        assert_eq!(
            organ(
                r#""registration": ["gedackt_8", "principal_8", "octave_4", "quint_2_2_3",
                    "superoctave_2", "mixture_iv", "trumpet_8", "oboe_8", "oboe_8"],
                    "touch": "detached""#
            ),
            Instrument::Organ(
                Organ::default()
                    .registration(Registration::new(OrganStop::ALL))
                    .touch(OrganTouch::Detached)
            )
        );
        assert_eq!(
            organ(r#""registration": [], "touch": "legato""#),
            Instrument::Organ(Organ::default().registration(Registration::new(&[])))
        );
        assert_eq!(
            organ(r#""touch": "articulated""#),
            Instrument::Organ(Organ::default().touch(OrganTouch::Articulated))
        );
    }

    #[test]
    fn reads_a_voice_and_leaves_out_what_is_its_default() {
        let instrument = |voice: &str| {
            let json = format!(
                r#"{{"note": {{"instrument": {{"voice": {voice}}}, "hz": 220, "length": 1}}}}"#
            );
            match parse(&json) {
                Ok(Sound::Note(note)) => Ok(note.instrument),
                Ok(sound) => panic!("{sound:?}"),
                Err(error) => Err(error),
            }
        };
        let read = |voice: &str| instrument(voice).unwrap_or_else(|e| panic!("{voice}: {e}"));
        assert_eq!(
            read(r#"{"singer": {"base": "male"}}"#),
            Instrument::Voice(Voice::new(Singer::male()))
        );
        assert_eq!(
            read(
                r#"{"singer": {"base": "female", "formant_scale": 1.1, "f2_scale": 0.9,
                    "tilt_db": -3, "breath": 1.5,
                    "vibrato_rate": 5, "vibrato_depth": 40, "attack": 100000},
                    "phone": {"vowel": {"formants": {"f1": 400, "f2": 1800, "f3": 2600}}},
                    "vowel_set": "classical", "vibrato": 0.5, "blend": "among",
                    "approach_for": 300000}"#
            ),
            Instrument::Voice(
                Voice::new(
                    Singer::female()
                        .formant_scale(1.1)
                        .f2_scale(0.9)
                        .tilt_db(-3.0)
                        .breath(1.5)
                        .vibrato_rate(5.0)
                        .vibrato_depth(40.0)
                        .attack(Micros(100_000))
                )
                .phone(Vowel::Formants(
                    VowelFormants::new(400.0, 1800.0).f3(2600.0)
                ))
                .vowel_set(VowelSet::Classical)
                .vibrato(0.5)
                .blend(VoiceBlend::Among)
                .approach_for(Micros(300_000))
            )
        );
        assert_eq!(
            read(r#"{"singer": {"base": "male", "persona": 7, "tilt_db": 1, "vibrato_rate": 5}}"#),
            Instrument::Voice(Voice::new(
                Singer::male().persona(7).tilt_db(1.0).vibrato_rate(5.0)
            ))
        );
        for (base, voice_type) in [
            ("bass", VoiceType::Bass),
            ("baritone", VoiceType::Baritone),
            ("tenor", VoiceType::Tenor),
            ("alto", VoiceType::Alto),
            ("mezzo", VoiceType::Mezzo),
            ("soprano", VoiceType::Soprano),
        ] {
            assert_eq!(
                read(&format!(
                    r#"{{"singer": {{"base": "{base}", "persona": 7}}}}"#
                )),
                Instrument::Voice(Voice::new(voice_type.singer().persona(7)))
            );
        }
        let male = || Voice::new(Singer::male());
        for (voice, expected) in [
            (r#""phone": "hum""#, male().phone(Phone::Hum)),
            (
                r#""phone": {"vowel": "o"}, "vowel_set": "contemporary", "blend": "lead""#,
                male().phone(Vowel::O).blend(VoiceBlend::Lead),
            ),
            (
                r#""phone": {"vowel": {"formants": {"f1": 300, "f2": 900, "f3": null}}}"#,
                male().phone(Vowel::Formants(VowelFormants::new(300.0, 900.0))),
            ),
            (r#""phone": {"vowel": "e"}"#, male().phone(Vowel::E)),
            (r#""phone": {"vowel": "u"}"#, male().phone(Vowel::U)),
            (
                r#""phone": {"vowel": {"formants": {"f1": 300, "f2": 900}}}"#,
                male().phone(Vowel::Formants(VowelFormants::new(300.0, 900.0))),
            ),
            (r#""approach_for": null, "blend": "alone""#, male()),
        ] {
            let json = format!(r#"{{"singer": {{"base": "male"}}, {voice}}}"#);
            assert_eq!(read(&json), Instrument::Voice(expected), "{json}");
        }
        for voice in [
            "{}",
            r#"{"singer": {}}"#,
            r#"{"singer": {"base": "male", "kind": "male"}}"#,
            r#"{"singer": {"base": "male", "persona": "typical"}}"#,
            r#"{"singer": {"base": "male", "closing": 0.2}}"#,
            r#"{"singer": {"base": "male", "h1_boost_db": 1}}"#,
            r#"{"singer": {"base": "male", "persona": -1}}"#,
            r#"{"singer": {"base": "male"}, "phone": null}"#,
            r#"{"singer": {"base": "male"}, "phone": "a"}"#,
            r#"{"singer": {"base": "male"}, "phone": {"vowel": {"formants":
                {"f1": 300, "f2": 900, "f4": 3000}}}}"#,
            r#"{"singer": {"base": "male"}, "vowel_set": null}"#,
            r#"{"singer": {"base": "male"}, "vibrato": null}"#,
            r#"{"singer": {"base": "male"}, "blend": null}"#,
            r#"{"singer": {"base": "male"}, "preview": {"high_band": true}}"#,
            r#"{"singer": {"base": "male"}, "vowel": "a"}"#,
        ] {
            assert!(instrument(voice).is_err(), "{voice}");
        }
        for field in [
            "persona",
            "formant_scale",
            "f2_scale",
            "tilt_db",
            "vibrato_rate",
            "breath",
            "vibrato_depth",
            "attack",
        ] {
            let voice = format!(r#"{{"singer": {{"base": "male", "{field}": null}}}}"#);
            assert!(instrument(&voice).is_err(), "{voice}");
        }
    }

    #[test]
    fn reads_a_phone_on_a_step_and_null_as_none() {
        let json = r#"{"run": {"instrument": {"voice": {"singer": {"base": "male"}}},
            "steps": [{"note": {"hz": 220, "length": 1, "phone": {"vowel": "i"}}},
                      {"note": {"hz": 247, "length": 1, "join": "slur", "phone": "hum"}},
                      {"note": {"hz": 262, "length": 1, "phone": null}}]}}"#;
        assert_eq!(
            parse(json).unwrap(),
            Sound::Run(Run::new(
                Instrument::Voice(Voice::new(Singer::male())),
                vec![
                    Step::sung(220.0, Micros(1), Join::Auto, Vowel::I),
                    Step::sung(247.0, Micros(1), Join::Slur, Phone::Hum),
                    Step::note(262.0, Micros(1)),
                ],
            ))
        );
    }

    #[test]
    fn reads_hz_bit_exactly() {
        let json = r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 1018.7052305878885,
            "length": 1}}"#;
        let Sound::Note(note) = parse(json).unwrap() else {
            panic!("not a note");
        };
        assert_eq!(note.hz.to_bits(), 1_018.705_230_587_888_5_f64.to_bits());
    }

    #[test]
    fn rejects_unknown_and_missing_fields() {
        for json in [
            r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440, "length": 1, "gain": 2}}"#,
            r#"{"note": {"instrument": {"plain_tone": {"x": 1}}, "hz": 440, "length": 1}}"#,
            r#"{"note": {"instrument": "plain_tone", "hz": 440, "length": 1}}"#,
            r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440}}"#,
            r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440, "length": 1.5}}"#,
            r#"{"note": {"instrument": {"flute": {}}, "hz": 440, "length": 1,
                "onset": {"tongued": {"attack_fraction": 0.5, "x": 1}}}}"#,
            r#"{"run": {"instrument": {"flute": {}}, "steps": [{"note": {"hz": 440,
                "length": 1, "join": {"onset": {"tongued": {"attack_fraction": 0.5,
                "x": 1}}}}}]}}"#,
            r#"{"Note": {"instrument": {"PlainTone": {}}, "hz": 440, "length": 1}}"#,
            r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440, "length": 1},
                "run": {"instrument": {"plain_tone": {}}, "steps": []}}"#,
            r#"{"note": {"instrument": {"flute": {"sound": null}}, "hz": 440, "length": 1}}"#,
            r#"{"hit": {"instrument": {"claves": {}}, "strength": null}}"#,
            r#"{"hit": {"instrument": {"claves": {}}, "seed": null}}"#,
            r#"{"hit": {"instrument": {"claves": {}}, "hz": 440}}"#,
            r#"{"hit": {}}"#,
            r#"{"note": {"instrument": {"harpsichord": {"registration": null}}, "hz": 440,
                "length": 1}}"#,
            r#"{"note": {"instrument": {"harpsichord": {"registration": ["back8"]}},
                "hz": 440, "length": 1}}"#,
            r#"{"note": {"instrument": {"organ": {"registration": null}}, "hz": 440,
                "length": 1}}"#,
            r#"{"note": {"instrument": {"organ": {"registration": ["principal8"]}},
                "hz": 440, "length": 1}}"#,
            r#"{"note": {"instrument": {"organ": {"touch": null}}, "hz": 440, "length": 1}}"#,
            r#"{"note": {"instrument": {"organ": {"stops": []}}, "hz": 440, "length": 1}}"#,
            "",
            "{",
        ] {
            assert!(parse(json).is_err(), "{json}");
        }
    }
}
