//! The instruments of a request, with their options.

use chiff::{
    Clarinet, ClarinetKind, ClarinetSound, Claves, Flute, FluteKind, FluteSound, Guitar,
    GuitarAttack, GuitarKind, Harp, HarpKind, Harpsichord, HarpsichordRegistration,
    HarpsichordStop, Instrument, Metronome, Micros, Organ, OrganStop, OrganTouch, PalmMute, Phone,
    Piano, PianoKind, PianoPedal, PlainTone, Registration, Singer, Swell, Voice, VoiceBlend,
    VoiceType, Vowel, VowelFormants, VowelSet,
};
use serde::Deserialize;

use super::given;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum InstrumentJson {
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
pub(super) struct Empty {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HarpJson {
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
pub(super) struct PianoJson {
    #[serde(default)]
    kind: PianoKindJson,
    #[serde(default)]
    pedal: PianoPedalJson,
}

/// A harpsichord as JSON: the stops drawn, by default those of
/// `HarpsichordRegistration::FULL`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HarpsichordJson {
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
pub(super) struct FluteJson {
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
pub(super) struct ClarinetJson {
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
pub(super) struct OrganJson {
    #[serde(default)]
    registration: RegistrationJson,
    #[serde(default)]
    touch: OrganTouchJson,
    /// Per cent open.
    #[serde(default = "open")]
    swell: u8,
}

fn open() -> u8 {
    Swell::OPEN.open()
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
    #[serde(rename = "bourdon_16")]
    Bourdon16,
    #[serde(rename = "flute_4")]
    Flute4,
    #[serde(rename = "krummhorn_8")]
    Krummhorn8,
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
pub(super) struct GuitarJson {
    #[serde(default)]
    kind: GuitarKindJson,
    #[serde(default)]
    attack: Option<GuitarAttackJson>,
    /// How firmly the palm rests on the strings, in per cent.
    #[serde(default)]
    palm_mute: u8,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct VoiceJson {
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
pub(super) enum PhoneJson {
    Vowel(VowelJson),
    Hum,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(super) enum VowelJson {
    A,
    E,
    I,
    O,
    U,
    Formants(FormantsJson),
}

#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(super) struct FormantsJson {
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
                let palm_mute = PalmMute::percent(guitar.palm_mute);
                let mut built = Guitar::default().palm_mute(palm_mute);
                built.kind = match guitar.kind {
                    GuitarKindJson::ArchTop => GuitarKind::ArchTop,
                    GuitarKindJson::FlatTop => GuitarKind::FlatTop,
                    GuitarKindJson::Classical => GuitarKind::Classical,
                };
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
                        OrganStopJson::Bourdon16 => OrganStop::Bourdon16,
                        OrganStopJson::Flute4 => OrganStop::Flute4,
                        OrganStopJson::Krummhorn8 => OrganStop::Krummhorn8,
                    })
                    .collect();
                Instrument::Organ(
                    Organ::default()
                        .registration(Registration::new(&stops))
                        .touch(match organ.touch {
                            OrganTouchJson::Legato => OrganTouch::Legato,
                            OrganTouchJson::Detached => OrganTouch::Detached,
                            OrganTouchJson::Articulated => OrganTouch::Articulated,
                        })
                        .swell(Swell::percent(organ.swell)),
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
