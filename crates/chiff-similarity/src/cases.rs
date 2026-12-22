//! The reference cases: per instrument a few notes across its range, and
//! a chord, a run or a hit where it plays them, at the test rate.

use chiff::{
    Chord, Clarinet, Claves, Flute, Guitar, GuitarStrings, Harp, Harpsichord, Hit, Instrument,
    Join, Metronome, Micros, Note, Phone, Piano, PlainTone, Run, Singer, Sound, Step, Strength,
    Voice, VoiceBlend, VoicePreview, Vowel,
};

use crate::measure::Probe;

/// The rate every case renders at.
pub const RATE: u32 = 44_100;

/// A sound to render and the pitches to find in it.
#[derive(Debug, Clone)]
pub struct Case {
    pub name: String,
    pub sound: Sound,
    pub probes: Vec<Probe>,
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
    }
}

/// A note struck or plucked, its pitch found in its first half second.
fn struck(name: &str, instrument: Instrument, midi: f64, length: i64) -> Case {
    Case {
        name: name.to_string(),
        sound: Sound::Note(Note::new(instrument, hz(midi), ms(length))),
        probes: probes(&[midi], 0.03, 0.53),
    }
}

/// A chord, each pitch found once all have started.
fn chord(name: &str, instrument: Instrument, midis: &[f64], length: i64) -> Case {
    Case {
        name: name.to_string(),
        sound: Sound::Chord(Chord::new(
            instrument,
            midis.iter().map(|&m| hz(m)).collect(),
            ms(length),
        )),
        probes: probes(midis, 0.25, 0.75),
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
    }
}

/// A hit, with the pitch of its partial found where it has one.
fn hit(name: &str, instrument: Instrument, strength: Strength, hz: Option<f64>) -> Case {
    let probes = hz.map(|hz| Probe {
        hz,
        from: 0.0,
        to: 0.03,
    });
    Case {
        name: name.to_string(),
        sound: Sound::Hit(Hit::new(instrument).strength(strength)),
        probes: probes.into_iter().collect(),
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
    let clarinet = || Instrument::Clarinet(Clarinet::default());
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
        struck("guitar-E2", guitar(), 40.0, 1500),
        struck("guitar-A3", guitar(), 57.0, 1500),
        struck("guitar-E5", guitar(), 76.0, 1500),
        chord(
            "guitar-E-major",
            guitar(),
            &[40.0, 47.0, 52.0, 56.0, 59.0, 64.0],
            1500,
        ),
        struck("nylon-A3", nylon(), 57.0, 1500),
        held("flute-G4", flute(), 67.0, 1200),
        held("flute-C6", flute(), 84.0, 1200),
        held(
            "flute-plain-A4",
            Instrument::Flute(Flute::default().vibrato(0.0)),
            69.0,
            1200,
        ),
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
        hit(
            "claves",
            Instrument::Claves(Claves::default()),
            Strength::Plain,
            None,
        ),
        hit(
            "claves-accented",
            Instrument::Claves(Claves::default()),
            Strength::Accented,
            None,
        ),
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
    use chiff::{Organ, Registration};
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
    ]
}
