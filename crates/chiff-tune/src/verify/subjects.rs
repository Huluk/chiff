//! The sounds checked: each a group of notes sung or played alike.

use std::ops::RangeInclusive;

use chiff::{
    Cello, CelloTechnique, Clarinet, ClarinetKind, ClarinetSound, Flute, FluteKind, FluteSound,
    Guitar, GuitarAttack, GuitarKind, Harp, HarpKind, Harpsichord, HarpsichordRegistration,
    Instrument, Micros, Phone, Piano, PianoKind, PianoPedal, PlainTone, Singer, Voice, VoiceBlend,
    VoiceType, Vowel, VowelSet,
};

use super::Settings;
use super::note::Listening;

/// How the notes of a group a semitone apart relate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neighbours {
    /// They sound alike.
    Alike,
    /// They may differ where harmonics cross narrow formants, but smoothly:
    /// those a quarter of a semitone apart sound alike.
    Crossing,
    /// They may differ: each is heard in a room of its own, or is a string of its own.
    Apart,
}

/// Notes alike but for their pitch.
pub struct Group {
    /// What it is, for a person to read.
    pub name: String,
    /// The notes' instrument, with its vibrato.
    pub instrument: Instrument,
    /// The piano's pedal.
    pub pedal: PianoPedal,
    /// The same without vibrato.
    pub steady: Instrument,
    /// The notes, as MIDI note numbers.
    pub keys: Vec<u8>,
    /// How long each is.
    pub length: Micros,
    /// Their A4 in Hz.
    pub a4: f64,
    /// Their seed.
    pub seed: u64,
    /// Whether they are timed.
    pub timed: bool,
    /// How their pitch is listened to.
    pub listening: Listening,
    /// How much further off it they may be than the limit, in cents.
    pub scatter: f64,
    /// How much weaker than the limit their fundamental may be, in dB.
    pub weaker: f64,
    /// How much louder than the limit they may be, in LU.
    pub louder: f64,
    /// How much softer than the limit they may be, in LU.
    pub softer: f64,
    /// How those a semitone apart relate.
    pub neighbours: Neighbours,
}

impl Group {
    /// The pitch of `key` in Hz.
    pub fn hz(&self, key: u8) -> f64 {
        self.a4 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
    }
}

/// The names `verify` takes, in the order it checks them.
pub const NAMES: [&str; 16] = [
    "plain",
    "piano",
    "harp",
    "pizzicato",
    "harpsichord",
    "guitar",
    "flute",
    "clarinet",
    "long",
    "male",
    "female",
    "types",
    "personas",
    "takes",
    "blends",
    "tunings",
];

const VOWELS: [Vowel; 5] = [Vowel::A, Vowel::E, Vowel::I, Vowel::O, Vowel::U];

/// How long a checked note is, and a long one, the longest chiff renders.
const NOTE: Micros = Micros(1_500_000);
const LONG: Micros = Micros(60_000_000);

/// How much louder than note loudness a long flute note may get, in LU: its
/// level is set by its first moments.
const HELD_LOUDER: f64 = 1.0;

/// As [`HELD_LOUDER`], for a voice, whose strength wanders more.
const SUNG_LOUDER: f64 = 2.0;

/// How a voice is listened to: once it speaks, as until then the detector
/// hears its breath.
pub const SUNG: Listening = Listening {
    from: 0.03,
    by_fundamental: false,
    until: 0.8,
};

/// How a guitar is listened to: once the thump of its body has died away,
/// as strong as recorded, which the detector hears as another pitch.
const PLUCKED: Listening = Listening {
    from: 0.05,
    by_fundamental: false,
    until: 0.8,
};

/// How a high pluck of a cello is listened to: once the finger's snap is over, while it
/// sounds.
const GONE_SOON: Listening = Listening {
    from: 0.03,
    by_fundamental: false,
    until: 0.2,
};

/// How much softer plucks of a cello may be, in LU: their peak, the finger's snap, keeps
/// them from note loudness, most of all from C#5 up, where they are gone within some 0.2 s.
const SNAPS: f64 = 1.0;
const DIES_SOON: f64 = 4.7;

/// How a voice in a room of its own is listened to: once all of the room's
/// reflections have arrived.
const IN_ROOM: Listening = Listening {
    from: SUNG.from + 0.05,
    by_fundamental: true,
    ..SUNG
};

/// How far off its pitch a voice among others sings on purpose, in cents,
/// how far a room carries its drift, and how much of a fundamental a room
/// may take, in dB (`room_keeps_db` in chiff's voice).
const SCATTER: f64 = 8.0;
const DRIFTS: f64 = 1.0;
const ROOM_TAKES: f64 = 6.0;

/// How much further off a take may be, in cents: the wavering of a man's voice
/// below C2 does not always even out over the 0.8 s heard, and leaves one
/// such note in forty 3 to 5 cents off.
const WANDERS: f64 = 2.0;

/// How much further off a harp's note may be, in cents: a partial's two swings
/// lie some cents apart, and which partials sound strongest differs by pluck.
/// Of 1728 notes with 16 seeds, 7 were 3 to 4.6 cents off.
const PLUCKED_ANEW: f64 = 2.0;

/// C2 to F6, where Tontreffer checks its instruments.
const CHECKED: RangeInclusive<u8> = 36..=89;

fn keys(range: RangeInclusive<u8>, step: u8) -> Vec<u8> {
    range.step_by(usize::from(step)).collect()
}

fn played(name: &str, instrument: Instrument, range: RangeInclusive<u8>, step: u8) -> Group {
    let low = *range.start().max(CHECKED.start());
    let high = *range.end().min(CHECKED.end());
    Group {
        name: name.to_string(),
        steady: instrument.clone(),
        instrument,
        pedal: PianoPedal::UP,
        keys: keys(low..=high, step),
        length: NOTE,
        a4: 440.0,
        seed: 0,
        timed: true,
        listening: Listening::default(),
        scatter: 0.0,
        weaker: 0.0,
        louder: 0.0,
        softer: 0.0,
        neighbours: Neighbours::Alike,
    }
}

fn sung(name: String, voice: Voice, keys: Vec<u8>) -> Group {
    Group {
        name,
        steady: Instrument::Voice(voice.clone().vibrato(0.0)),
        instrument: Instrument::Voice(voice),
        pedal: PianoPedal::UP,
        keys,
        length: NOTE,
        a4: 440.0,
        seed: 0,
        timed: false,
        listening: SUNG,
        scatter: 0.0,
        weaker: 0.0,
        louder: 0.0,
        softer: 0.0,
        neighbours: Neighbours::Crossing,
    }
}

fn phone_name(phone: Phone) -> String {
    format!("{phone:?}")
        .to_lowercase()
        .replace(['(', ')'], " ")
        .trim()
        .to_string()
}

fn type_name(voice_type: VoiceType) -> String {
    format!("{voice_type:?}").to_lowercase()
}

/// The groups of `name`, one of [`NAMES`].
pub fn groups(name: &str, settings: &Settings) -> Vec<Group> {
    let (step, takes) = (settings.step, settings.personas);
    match name {
        "plain" => vec![played(
            name,
            Instrument::PlainTone(PlainTone::default()),
            CHECKED,
            step,
        )],
        "piano" => [
            ("piano, pedal up", PianoKind::Grand, PianoPedal::UP),
            ("piano, pedal down", PianoKind::Grand, PianoPedal::DOWN),
            ("upright, pedal up", PianoKind::Upright, PianoPedal::UP),
            ("upright, pedal down", PianoKind::Upright, PianoPedal::DOWN),
        ]
        .map(|(name, kind, pedal)| {
            let piano = Piano::default().kind(kind);
            Group {
                pedal,
                ..played(name, Instrument::Piano(piano), CHECKED, step)
            }
        })
        .into(),
        "harp" => [("harp", HarpKind::Concert), ("folk harp", HarpKind::Folk)]
            .map(|(name, kind)| {
                let harp = Harp::default().kind(kind);
                Group {
                    // Each string close to a recorded one, unlike the next.
                    scatter: PLUCKED_ANEW,
                    neighbours: Neighbours::Apart,
                    ..played(name, Instrument::Harp(harp), CHECKED, step)
                }
            })
            .into(),
        "pizzicato" => {
            let cello = Cello::default().technique(CelloTechnique::Pizzicato);
            let group = |name, keys, listening, softer| Group {
                // Each string close to a recorded one, unlike the next.
                scatter: PLUCKED_ANEW,
                neighbours: Neighbours::Apart,
                listening,
                softer,
                ..played(name, Instrument::Cello(cello.clone()), keys, step)
            };
            vec![
                group("pizzicato", 36..=72, PLUCKED, SNAPS),
                group("pizzicato, high", 73..=82, GONE_SOON, DIES_SOON),
            ]
        }
        "harpsichord" => HarpsichordRegistration::PRESETS
            .iter()
            .map(|&registration| {
                let stops: Vec<String> = registration.stops().map(|s| format!("{s:?}")).collect();
                let harpsichord = Harpsichord::default().registration(registration);
                played(
                    &format!("harpsichord, {}", stops.join(" ")),
                    Instrument::Harpsichord(harpsichord),
                    CHECKED,
                    step,
                )
            })
            .collect(),
        "guitar" => [
            ("archtop", GuitarKind::ArchTop),
            ("flat-top", GuitarKind::FlatTop),
            ("classical", GuitarKind::Classical),
        ]
        .into_iter()
        .flat_map(|(what, kind)| {
            [
                ("pick", GuitarAttack::Pick),
                ("finger", GuitarAttack::Finger),
            ]
            .map(|(how, attack)| {
                let guitar = Guitar::default().kind(kind).attack(attack);
                Group {
                    listening: PLUCKED,
                    ..played(
                        &format!("guitar, {what}, {how}"),
                        Instrument::Guitar(guitar),
                        37..=88,
                        step,
                    )
                }
            })
        })
        .collect(),
        "flute" => flutes(step),
        "clarinet" => clarinets(step),
        "long" => long(),
        "male" => phones("male", Singer::male(), step),
        "female" => phones("female", Singer::female(), step),
        "types" => VoiceType::ALL
            .into_iter()
            .flat_map(|t| {
                VOWELS.map(|vowel| {
                    let name = format!("{}, {}", type_name(t), phone_name(vowel.into()));
                    sung(
                        name,
                        Voice::new(t.singer()).phone(vowel),
                        keys(t.range(), step),
                    )
                })
            })
            .collect(),
        "personas" => VoiceType::ALL
            .into_iter()
            .flat_map(|t| (0..settings.personas).map(move |seed| (t, seed)))
            .flat_map(|(t, seed)| {
                [Vowel::A, Vowel::I, Vowel::U].map(|vowel| Group {
                    seed: seed + 1,
                    ..sung(
                        format!(
                            "{} persona {seed}, {}",
                            type_name(t),
                            phone_name(vowel.into())
                        ),
                        Voice::new(t.singer().persona(seed)).phone(vowel),
                        keys(t.range(), 5 * step),
                    )
                })
            })
            .collect(),
        "takes" => [("male", Singer::male()), ("female", Singer::female())]
            .into_iter()
            .flat_map(|(name, singer)| {
                (1..=settings.personas).map(move |seed| {
                    let voice = Voice::new(singer.clone());
                    let keys = keys(singer.compass(), 5 * step);
                    Group {
                        seed,
                        scatter: WANDERS,
                        ..sung(format!("{name}, take {seed}"), voice, keys)
                    }
                })
            })
            .collect(),
        "blends" => [("male", Singer::male()), ("female", Singer::female())]
            .into_iter()
            .flat_map(|(name, singer)| {
                [
                    ("leading", VoiceBlend::Lead),
                    ("among others", VoiceBlend::Among),
                ]
                .into_iter()
                .flat_map(move |(how, blend)| (0..=takes).map(move |seed| (how, blend, seed)))
                .map(move |(how, blend, seed)| {
                    let voice = Voice::new(singer.clone()).blend(blend);
                    let step = if seed == 0 { step } else { 5 * step };
                    Group {
                        seed,
                        neighbours: Neighbours::Apart,
                        listening: IN_ROOM,
                        scatter: match blend {
                            VoiceBlend::Among => DRIFTS + SCATTER,
                            _ => DRIFTS,
                        },
                        weaker: ROOM_TAKES,
                        ..sung(
                            format!("{name}, {how}, take {seed}"),
                            voice,
                            keys(singer.compass(), step),
                        )
                    }
                })
            })
            .collect(),
        "tunings" => [("male", Singer::male()), ("female", Singer::female())]
            .into_iter()
            .flat_map(|(name, singer)| {
                [390.0, 415.0, 480.0].map(|a4| {
                    let compass = singer.compass();
                    let (low, high) = (*compass.start(), *compass.end());
                    let ends = (low..low + 5).chain(high - 4..=high).collect();
                    Group {
                        a4,
                        ..sung(
                            format!("{name} at A4 = {a4} Hz"),
                            Voice::new(singer.clone()),
                            ends,
                        )
                    }
                })
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Notes held for a minute, low, in the middle and high, listened to from
/// start to end.
fn long() -> Vec<Group> {
    let sung = |name: &str, singer| {
        let voice = Voice::new(singer);
        self::sung(name.to_string(), voice, Vec::new())
    };
    let flute = Flute::default();
    let steady_flute = Instrument::Flute(flute.clone().vibrato(0.0));
    let plain = Instrument::PlainTone(PlainTone::default());
    let clarinet = Instrument::Clarinet(Clarinet::default());
    [
        (played("plain", plain, CHECKED, 1), [36, 57, 84]),
        (
            Group {
                steady: steady_flute,
                ..played("flute", Instrument::Flute(flute), 48..=89, 1)
            },
            [48, 69, 86],
        ),
        (played("clarinet", clarinet, CHECKED, 1), [50, 62, 82]),
        (sung("male", Singer::male()), [40, 52, 65]),
        (sung("female", Singer::female()), [57, 69, 81]),
    ]
    .map(|(group, keys)| Group {
        name: format!("{}, held for a minute", group.name),
        keys: keys.to_vec(),
        length: LONG,
        listening: Listening {
            until: LONG.0 as f64 / 1e6,
            ..group.listening
        },
        timed: false,
        louder: match group.instrument {
            Instrument::Flute(_) => HELD_LOUDER,
            Instrument::Voice(_) => SUNG_LOUDER,
            _ => 0.0,
        },
        ..group
    })
    .into()
}

/// The flute as fitted, then each kind alone over its range, the piccolo to
/// E6.
fn flutes(step: u8) -> Vec<Group> {
    let flute = |name: &str, sound, range| {
        let flute = Flute::default().sound(sound);
        Group {
            steady: Instrument::Flute(flute.clone().vibrato(0.0)),
            ..played(name, Instrument::Flute(flute), range, step)
        }
    };
    let alone = |name, kind: FluteKind, high: u8| {
        let range = kind.range();
        flute(
            name,
            FluteSound::Only(kind),
            *range.start()..=high.min(*range.end()),
        )
    };
    vec![
        flute("flute", FluteSound::Blend, 48..=96),
        alone("bass flute", FluteKind::Bass, 89),
        alone("alto flute", FluteKind::Alto, 89),
        alone("concert flute", FluteKind::Concert, 89),
        alone("piccolo", FluteKind::Piccolo, 88),
    ]
}

/// The clarinet as fitted, then each kind alone over its range.
fn clarinets(step: u8) -> Vec<Group> {
    let clarinet = |name: &str, sound, range| {
        let clarinet = Clarinet::default().sound(sound);
        played(name, Instrument::Clarinet(clarinet), range, step)
    };
    let alone = |name, kind: ClarinetKind| clarinet(name, ClarinetSound::Only(kind), kind.range());
    vec![
        clarinet("clarinet", ClarinetSound::Blend, CHECKED),
        alone("bass clarinet", ClarinetKind::Bass),
        alone("B♭ clarinet", ClarinetKind::BFlat),
    ]
}

/// `singer` over all it is made for: every vowel in both sets, and humming.
fn phones(name: &str, singer: Singer, step: u8) -> Vec<Group> {
    let keys = keys(singer.compass(), step);
    let mut groups = Vec::new();
    for (set, set_name) in [
        (VowelSet::Contemporary, "contemporary"),
        (VowelSet::Classical, "classical"),
    ] {
        for vowel in VOWELS {
            let voice = Voice::new(singer.clone()).phone(vowel).vowel_set(set);
            groups.push(Group {
                timed: vowel == Vowel::A,
                ..sung(
                    format!("{name}, {set_name}, {}", phone_name(vowel.into())),
                    voice,
                    keys.clone(),
                )
            });
        }
    }
    let hum = Voice::new(singer).phone(Phone::Hum);
    groups.push(Group {
        timed: true,
        ..sung(format!("{name}, humming"), hum, keys)
    });
    groups
}

/// A line of notes, each with its vowel if it is sung.
pub struct Line {
    /// What it is.
    pub name: String,
    /// Who plays it, without vibrato.
    pub instrument: Instrument,
    /// Its notes.
    pub notes: Vec<(u8, Option<Vowel>)>,
}

/// How long each note of a line is.
pub const LINE_NOTE: Micros = Micros(600_000);

/// How much longer the last note of a voice's line is, and not listened to: the singer
/// eases off there.
pub const EASES_OFF: Micros = Micros(450_000);

/// The lines of `name`, one of [`NAMES`]: Tontreffer's melody in the middle
/// of its range, and for a voice its vowels changing, and leaps.
pub fn lines(name: &str) -> Vec<Line> {
    let melody = |base: u8| [base, base + 2, base + 4, base + 2, base + 7].map(|key| (key, None));
    let played = |base, instrument| Line {
        name: format!("{name}, melody"),
        instrument,
        notes: melody(base).to_vec(),
    };
    match name {
        "flute" => vec![played(64, Instrument::Flute(Flute::default().vibrato(0.0)))],
        "clarinet" => vec![played(62, Instrument::Clarinet(Clarinet::default()))],
        "male" => sung_lines(name, Singer::male(), 48),
        "female" => sung_lines(name, Singer::female(), 67),
        _ => Vec::new(),
    }
}

fn sung_lines(name: &str, singer: Singer, base: u8) -> Vec<Line> {
    let mut lines = Vec::new();
    for (set, set_name) in [
        (VowelSet::Contemporary, "contemporary"),
        (VowelSet::Classical, "classical"),
    ] {
        let voice = Voice::new(singer.clone()).vibrato(0.0).vowel_set(set);
        let vowels = |steps: [u8; 5]| {
            steps
                .into_iter()
                .zip(VOWELS)
                .map(|(step, vowel)| (base + step, Some(vowel)))
                .collect()
        };
        for (what, steps) in [("melody", [0, 2, 4, 2, 7]), ("leaps", [0, 12, 5, 17, 0])] {
            lines.push(Line {
                name: format!("{name}, {set_name}, {what}"),
                instrument: Instrument::Voice(voice.clone()),
                notes: vowels(steps),
            });
        }
    }
    lines.push(Line {
        name: format!("{name}, humming, melody"),
        instrument: Instrument::Voice(Voice::new(singer).vibrato(0.0).phone(Phone::Hum)),
        notes: [0, 2, 4, 2, 7].map(|step| (base + step, None)).to_vec(),
    });
    lines
}
