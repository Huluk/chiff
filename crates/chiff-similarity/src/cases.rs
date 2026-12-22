//! The reference cases: per instrument a few notes across its range, and
//! a chord, a run or a hit where it plays them, at the rate of each case
//! (44.1 kHz unless it names another).

use chiff::{
    Accent, Chord, Clarinet, Claves, Direction, Flute, FluteKind, FluteSound, Guitar, GuitarAttack,
    GuitarStrings, Harp, Harpsichord, Hit, Instrument, Join, Metronome, Micros, Note, Onset, Phone,
    Piano, PlainTone, Run, Singer, Sound, Spread, Step, Strength, Voice, VoiceBlend, VoicePreview,
    Vowel,
};

use crate::measure::Probe;

/// The rate a case renders at unless it names another.
pub const RATE: u32 = 44_100;

/// A sound to render at `rate` and the pitches to find in it.
#[derive(Debug, Clone)]
pub struct Case {
    pub name: String,
    pub sound: Sound,
    pub probes: Vec<Probe>,
    pub rate: u32,
}

fn hz(midi: f64) -> f64 {
    440.0 * 2f64.powf((midi - 69.0) / 12.0)
}

fn ms(ms: i64) -> Micros {
    Micros::from_millis(ms)
}

/// Probes at `midis` from `from` to `to` seconds.
fn probes(midis: &[f64], from: f64, to: f64) -> Vec<Probe> {
    midis
        .iter()
        .map(|&m| Probe {
            hz: hz(m),
            from,
            to,
        })
        .collect()
}

/// A note held `length` ms, its pitch found past its attack.
fn held(name: &str, instrument: Instrument, midi: f64, length: i64) -> Case {
    let seconds = length as f64 / 1000.0;
    Case {
        name: name.to_string(),
        sound: Sound::Note(Note::new(instrument, hz(midi), ms(length))),
        probes: probes(&[midi], 0.3, seconds - 0.1),
        rate: RATE,
    }
}

/// A note struck or plucked, its pitch found in its first half second.
fn struck(name: &str, instrument: Instrument, midi: f64, length: i64) -> Case {
    Case {
        name: name.to_string(),
        sound: Sound::Note(Note::new(instrument, hz(midi), ms(length))),
        probes: probes(&[midi], 0.03, 0.53),
        rate: RATE,
    }
}

/// A chord, each pitch found once all have started.
fn chord(name: &str, instrument: Instrument, midis: &[f64], length: i64) -> Case {
    played(name, instrument, midis, length, |c| c)
}

/// A chord as [`chord`], played as `how` says (direction, accent,
/// spread).
fn played(
    name: &str,
    instrument: Instrument,
    midis: &[f64],
    length: i64,
    how: impl FnOnce(Chord) -> Chord,
) -> Case {
    let chord = Chord::new(
        instrument,
        midis.iter().map(|&m| hz(m)).collect(),
        ms(length),
    );
    Case {
        name: name.to_string(),
        sound: Sound::Chord(how(chord)),
        probes: probes(midis, 0.25, 0.75),
        rate: RATE,
    }
}

/// A run of `steps` (pitch, length in ms, vowel), each pitch found within
/// its note.
fn run(name: &str, instrument: Instrument, steps: &[(f64, i64, Option<Vowel>)]) -> Case {
    let mut at = 0.0;
    let mut found = Vec::new();
    let sung = steps
        .iter()
        .map(|&(midi, length, vowel)| {
            let seconds = length as f64 / 1000.0;
            found.push(Probe {
                hz: hz(midi),
                from: at + 0.15,
                to: at + seconds - 0.05,
            });
            at += seconds;
            match vowel {
                Some(v) => Step::sung(hz(midi), ms(length), Join::Auto, v),
                None => Step::note(hz(midi), ms(length)),
            }
        })
        .collect();
    Case {
        name: name.to_string(),
        sound: Sound::Run(Run::new(instrument, sung)),
        probes: found,
        rate: RATE,
    }
}

/// A hit, with the pitch of its partial found where it has one.
fn hit(name: &str, instrument: Instrument, strength: Strength, hz: Option<f64>) -> Case {
    seeded(name, instrument, strength, 0, hz)
}

/// A hit as [`hit`], of `seed`.
fn seeded(
    name: &str,
    instrument: Instrument,
    strength: Strength,
    seed: u64,
    hz: Option<f64>,
) -> Case {
    let probes = hz.map(|hz| Probe {
        hz,
        from: 0.0,
        to: 0.03,
    });
    Case {
        name: name.to_string(),
        sound: Sound::Hit(Hit::new(instrument).strength(strength).seed(seed)),
        probes: probes.into_iter().collect(),
        rate: RATE,
    }
}

fn voice(singer: Singer, phone: impl Into<Phone>) -> Instrument {
    Instrument::Voice(Voice::new(singer).phone(phone))
}

/// The cases of the instruments in chiff itself.
pub fn chiff() -> Vec<Case> {
    let plain = || Instrument::PlainTone(PlainTone::default());
    let piano = || Instrument::Piano(Piano::default());
    let harpsichord = || Instrument::Harpsichord(Harpsichord::default());
    let harp = || Instrument::Harp(Harp::default());
    let guitar = || Instrument::Guitar(Guitar::default());
    let nylon = || Instrument::Guitar(Guitar::default().strings(GuitarStrings::Nylon));
    let flute = || Instrument::Flute(Flute::default());
    let only = |kind| Instrument::Flute(Flute::default().sound(FluteSound::Only(kind)));
    let clarinet = || Instrument::Clarinet(Clarinet::default());
    let claves = || Instrument::Claves(Claves::default());
    let cmaj7 = [48.0, 52.0, 55.0, 59.0];
    let (male, female) = (Singer::male, Singer::female);
    vec![
        held("plain-A2", plain(), 45.0, 1000),
        held("plain-A4", plain(), 69.0, 1000),
        held("plain-C6", plain(), 84.0, 1000),
        struck("piano-C2", piano(), 36.0, 1500),
        struck("piano-C4", piano(), 60.0, 1500),
        struck("piano-C6", piano(), 84.0, 1000),
        struck("harpsichord-C2", harpsichord(), 36.0, 1000),
        struck("harpsichord-C4", harpsichord(), 60.0, 1000),
        struck("harpsichord-C6", harpsichord(), 84.0, 1000),
        struck("harp-C3", harp(), 48.0, 1000),
        struck("harp-C4", harp(), 60.0, 1000),
        struck("harp-C6", harp(), 84.0, 1000),
        chord("harp-C4-E4-G4", harp(), &[60.0, 64.0, 67.0], 1500),
        played(
            "harp-C4-E4-G4-falling",
            harp(),
            &[60.0, 64.0, 67.0],
            1500,
            |c| c.direction(Direction::Falling),
        ),
        struck("guitar-E2", guitar(), 40.0, 1500),
        struck("guitar-A3", guitar(), 57.0, 1500),
        struck("guitar-E5", guitar(), 76.0, 1500),
        struck(
            "guitar-A3-pick",
            Instrument::Guitar(Guitar::default().attack(GuitarAttack::Pick)),
            57.0,
            1500,
        ),
        Case {
            rate: 48_000,
            ..struck("guitar-A3-48k", guitar(), 57.0, 1500)
        },
        chord(
            "guitar-E-major",
            guitar(),
            &[40.0, 47.0, 52.0, 56.0, 59.0, 64.0],
            1500,
        ),
        chord("guitar-Cmaj7", guitar(), &cmaj7, 1500),
        chord(
            "guitar-Cmaj7-finger",
            Instrument::Guitar(Guitar::default().attack(GuitarAttack::Finger)),
            &cmaj7,
            1500,
        ),
        played("guitar-Cmaj7-accent", guitar(), &cmaj7, 1500, |c| {
            c.accent(Accent::new(2, 6.0))
        }),
        played("guitar-Cmaj7-spread", guitar(), &cmaj7, 1500, |c| {
            c.spread(Spread::Offsets(vec![ms(0), ms(90), ms(30), ms(60)]))
        }),
        struck("nylon-A3", nylon(), 57.0, 1500),
        held("flute-G4", flute(), 67.0, 1200),
        held("flute-C6", flute(), 84.0, 1200),
        held(
            "flute-plain-A4",
            Instrument::Flute(Flute::default().vibrato(0.0)),
            69.0,
            1200,
        ),
        Case {
            sound: Sound::Note(
                Note::new(flute(), hz(69.0), ms(1200)).onset(Onset::Tongued {
                    attack_fraction: 0.3,
                }),
            ),
            ..held("flute-A4-tongued", flute(), 69.0, 1200)
        },
        held("flute-bass-G3", only(FluteKind::Bass), 55.0, 1200),
        held("flute-alto-D4", only(FluteKind::Alto), 62.0, 1200),
        held("flute-concert-A5", only(FluteKind::Concert), 81.0, 1200),
        held("flute-piccolo-A6", only(FluteKind::Piccolo), 93.0, 1200),
        run(
            "flute-run",
            flute(),
            &[
                (72.0, 400, None),
                (74.0, 400, None),
                (76.0, 400, None),
                (79.0, 600, None),
            ],
        ),
        held("clarinet-A2", clarinet(), 45.0, 1200),
        held("clarinet-D3", clarinet(), 50.0, 1200),
        held("clarinet-G4", clarinet(), 67.0, 1200),
        held("clarinet-C6", clarinet(), 84.0, 1200),
        run(
            "clarinet-run",
            clarinet(),
            &[
                (67.0, 400, None),
                (69.0, 400, None),
                (71.0, 400, None),
                (72.0, 600, None),
            ],
        ),
        held("male-a-C3", voice(male(), Vowel::A), 48.0, 1500),
        held("male-i-G3", voice(male(), Vowel::I), 55.0, 1500),
        held("male-hum-C3", voice(male(), Phone::Hum), 48.0, 1500),
        held("female-e-F3", voice(female(), Vowel::E), 53.0, 1500),
        held("female-o-C5", voice(female(), Vowel::O), 72.0, 1500),
        held(
            "female-a-A4-among",
            Instrument::Voice(
                Voice::new(female())
                    .phone(Vowel::A)
                    .blend(VoiceBlend::Among),
            ),
            69.0,
            1500,
        ),
        held(
            "female-e-A4-preview",
            Instrument::Voice(
                Voice::new(female())
                    .phone(Vowel::E)
                    .preview(VoicePreview::default().high_band(true)),
            ),
            69.0,
            1500,
        ),
        run(
            "male-run",
            voice(male(), Vowel::A),
            &[
                (48.0, 500, Some(Vowel::A)),
                (52.0, 500, Some(Vowel::E)),
                (55.0, 700, Some(Vowel::O)),
            ],
        ),
        hit("claves", claves(), Strength::Plain, None),
        hit("claves-accented", claves(), Strength::Accented, None),
        seeded("claves-seed-7", claves(), Strength::Plain, 7, None),
        hit(
            "metronome",
            Instrument::Metronome(Metronome::default()),
            Strength::Plain,
            Some(1600.0),
        ),
        hit(
            "metronome-accented",
            Instrument::Metronome(Metronome::default()),
            Strength::Accented,
            Some(2000.0),
        ),
    ]
}

/// The organ's cases, rendered with the stops of chiff-organ.
#[cfg(feature = "organ")]
pub fn organ() -> Vec<Case> {
    use chiff::{Organ, OrganTouch, Registration};
    let organ = |r: Registration| Instrument::Organ(Organ::default().registration(r));
    vec![
        held("organ-light-C4", organ(Registration::LIGHT), 60.0, 1500),
        held("organ-soft-C3", organ(Registration::SOFT), 48.0, 1500),
        held("organ-bright-C5", organ(Registration::BRIGHT), 72.0, 1500),
        held("organ-plenum-C2", organ(Registration::PLENUM), 36.0, 1500),
        held("organ-trumpet-C4", organ(Registration::TRUMPET), 60.0, 1500),
        held("organ-oboe-G4", organ(Registration::OBOE), 67.0, 1500),
        run(
            "organ-light-run",
            organ(Registration::LIGHT),
            &[(60.0, 600, None), (64.0, 600, None), (67.0, 900, None)],
        ),
        run(
            "organ-light-run-detached",
            Instrument::Organ(
                Organ::default()
                    .registration(Registration::LIGHT)
                    .touch(OrganTouch::Detached),
            ),
            &[(60.0, 600, None), (64.0, 600, None), (67.0, 900, None)],
        ),
    ]
}
