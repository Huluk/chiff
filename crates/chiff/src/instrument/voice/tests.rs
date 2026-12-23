use super::Base;
use super::kind::{FEMALE, MALE};
use super::model::{sung_formants, third_formant};
use super::onset::{BUDGET, JUDGED, SHORTEST, Take, onset_for};
use crate::fixtures::{BIT_EXACT, double, fields, fnv, int, sound_miss};
use crate::pitch::hz_of;
use crate::random::Random;
use crate::time::samples_for;
use crate::{
    Capability, Chord, Error, Flute, Instrument, InstrumentKind, Join, Micros, Note, Onset, Phone,
    Renderer, Run, Singer, Sound, Step, Voice, VoiceBlend, VoiceType, Vowel, VowelFormants,
    VowelSet, revision,
};

const VOICE: &str = include_str!("fixtures.txt");
const RUNS: &str = include_str!("runs.txt");
const BLENDS: &str = include_str!("blends.txt");

/// The rate Tontreffer's vibrato swings at in the take for `seed`: 5.5 Hz
/// alone, else drawn.
fn dart_rate(seed: i64) -> f64 {
    if seed == 0 {
        return 5.5;
    }
    let mut random = Random::new(seed);
    random.next_double();
    let (low, high) = Take::RATES;
    low + (high - low) * random.next_double()
}

/// The singer's rate that a take moves to exactly `rate`.
fn rate_before(take: &Take, singer: &Singer, rate: f64) -> f64 {
    let moved = |own| take.vibrato_rate_of(&singer.clone().vibrato_rate(own));
    let own = rate - (moved(rate) - rate);
    [own, own.next_down(), own.next_up()]
        .into_iter()
        .find(|&own| moved(own) == rate)
        .unwrap()
}

/// A singer written as its fields, `name=value,..`, or `-`, of
/// Tontreffer's voices, singing with `seed`: at Tontreffer's rate and
/// strong vibrato but for the fields.
fn singer_of(base: &str, spec: &str, seed: i64) -> Singer {
    let singer = match base {
        "male" => Singer::of(Base::TontrefferMale),
        "female" => Singer::of(Base::TontrefferFemale),
        other => panic!("unknown singer {other}"),
    };
    let rate = rate_before(&Take::of(seed), &singer, dart_rate(seed));
    let mut singer = singer.vibrato_rate(rate).vibrato_depth(70.0);
    if spec == "-" {
        return singer;
    }
    for pair in spec.split(',') {
        let (name, value) = pair.split_once('=').unwrap();
        let value: f64 = value.parse().unwrap();
        singer = match name {
            "formant_scale" => singer.formant_scale(value),
            "f2_scale" => singer.f2_scale(value),
            "closing" => Singer {
                closing: value,
                ..singer
            },
            "tilt_db" => singer.tilt_db(value),
            "h1_boost_db" => Singer {
                h1_boost_db: value,
                ..singer
            },
            "breath" => singer.breath(value),
            "vibrato_rate" => singer.vibrato_rate(value),
            "vibrato_depth" => singer.vibrato_depth(value),
            "attack_ms" => singer.attack(Micros::from_millis(value as i64)),
            other => panic!("unknown field {other}"),
        };
    }
    singer
}

fn phone_of(field: &str) -> Phone {
    match field {
        "a" => Vowel::A.into(),
        "e" => Vowel::E.into(),
        "i" => Vowel::I.into(),
        "o" => Vowel::O.into(),
        "u" => Vowel::U.into(),
        "hum" => Phone::Hum,
        formants => {
            let hz: Vec<f64> = formants[2..]
                .split([':', '/'])
                .map(|f| f.parse().unwrap())
                .collect();
            Vowel::Formants(VowelFormants::new(hz[0], hz[1]).f3(hz[2])).into()
        }
    }
}

/// The voice of a fixture line's fields: base, phone, set, share,
/// approach, high band, singer; singing with `seed`.
fn voice_of(fields: &[&str], seed: i64) -> Voice {
    let voice = Voice::new(singer_of(fields[0], fields[6], seed))
        .phone(phone_of(fields[1]))
        .vowel_set(match fields[2] {
            "classical" => VowelSet::Classical,
            _ => VowelSet::Contemporary,
        })
        .vibrato(double(fields[3]))
        .__high_band(fields[5] == "1");
    match fields[4] {
        "-" => voice,
        approach => voice.approach_for(Micros(int(approach))),
    }
}

/// The rate and note of a fixture line.
fn note_of(line: &[&str]) -> (u32, Note) {
    let fields = [
        line[5], line[6], line[7], line[8], line[9], line[10], line[11],
    ];
    let seed: u64 = line[4].parse().unwrap();
    let note = Note::new(
        Instrument::Voice(voice_of(&fields, seed as i64)),
        double(line[2]),
        Micros(int(line[3])),
    )
    .seed(seed);
    (int(line[1]) as u32, note)
}

/// The rate and run of a run's fixture line.
fn run_of(line: &[&str]) -> (u32, Run) {
    let steps = line[10]
        .split(',')
        .map(|step| {
            let parts: Vec<&str> = step.split(':').collect();
            if parts[0] == "r" {
                return Step::rest(Micros(int(parts[1])));
            }
            let (hz, length) = (double(parts[1]), Micros(int(parts[2])));
            let join = match parts[3] {
                "s" => Join::Slur,
                "o" => Join::Onset(Onset::Natural),
                _ => Join::Auto,
            };
            if parts[4] == "-" {
                return Step::joined(hz, length, join);
            }
            Step::sung(hz, length, join, phone_of(parts[4]))
        })
        .collect();
    let seed: u64 = line[2].parse().unwrap();
    let voice = voice_of(&line[3..10], seed as i64);
    let run = Run::new(Instrument::Voice(voice), steps).seed(seed);
    (int(line[1]) as u32, run)
}

/// Bit for bit against Tontreffer at 9c4d57a1d on the fixtures' platform
/// (named in their header). Elsewhere each sample of the lines stored in
/// full is within 2^-20 of Tontreffer's, and the hashed lines are skipped.
#[test]
fn sings_as_dart() {
    let mut checked = 0;
    let mut misses = Vec::new();
    for line in fields(VOICE) {
        let kind = line[12];
        if !BIT_EXACT && kind != "full" {
            continue;
        }
        let (rate, note) = note_of(&line);
        let got = Renderer::new(rate)
            .unwrap()
            .render(&Sound::Note(note))
            .unwrap()
            .samples;
        if let Some(miss) = sound_miss(&got, kind, &line[13..]) {
            misses.push(format!("{}: {miss}", line[..12].join(" ")));
        }
        checked += 1;
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
    assert_eq!(checked, if BIT_EXACT { 57 } else { 5 });
}

/// Runs bit for bit against Tontreffer's `VoiceMelody` at 9c4d57a1d, as
/// [`sings_as_dart`].
#[test]
fn sings_runs_as_dart() {
    let mut checked = 0;
    let mut misses = Vec::new();
    for line in fields(RUNS) {
        let kind = line[11];
        if !BIT_EXACT && kind != "full" {
            continue;
        }
        let (rate, run) = run_of(&line);
        let got = Renderer::new(rate)
            .unwrap()
            .render(&Sound::Run(run))
            .unwrap()
            .samples;
        if let Some(miss) = sound_miss(&got, kind, &line[12..]) {
            misses.push(format!("{}: {miss}", line[..11].join(" ")));
        }
        checked += 1;
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
    assert_eq!(checked, if BIT_EXACT { 29 } else { 5 });
}

/// Blended notes against Tontreffer's `singInChoir` at 9c4d57a1d, as
/// [`sings_as_dart`].
#[test]
fn sings_blends_as_dart() {
    let mut checked = 0;
    let mut misses = Vec::new();
    for line in fields(BLENDS) {
        let kind = line[13];
        if !BIT_EXACT && kind != "full" {
            continue;
        }
        let (rate, mut note) = note_of(&line);
        let Instrument::Voice(voice) = note.instrument else {
            unreachable!()
        };
        note.instrument = Instrument::Voice(voice.blend(match line[12] {
            "lead" => VoiceBlend::Lead,
            _ => VoiceBlend::Among,
        }));
        let got = Renderer::new(rate)
            .unwrap()
            .render(&Sound::Note(note))
            .unwrap()
            .samples;
        if let Some(miss) = sound_miss(&got, kind, &line[14..]) {
            misses.push(format!("{}: {miss}", line[..13].join(" ")));
        }
        checked += 1;
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
    assert_eq!(checked, if BIT_EXACT { 28 } else { 1 });
}

/// A blended run is 50 ms longer than its steps, sung otherwise than
/// alone; rests only stay silence of their length.
#[test]
fn blends_runs_as_notes() {
    let ms = Micros::from_millis;
    let among = Instrument::Voice(Voice::new(Singer::male()).blend(VoiceBlend::Among));
    let one = sing_run(among.clone(), vec![Step::note(220.0, ms(300))]).unwrap();
    assert_eq!(one.len(), samples_for(ms(350), 8000) as usize);
    let steps = vec![
        Step::note(220.0, ms(200)),
        Step::rest(ms(100)),
        Step::note(246.94, ms(200)),
    ];
    let blended = sing_run(among.clone(), steps.clone()).unwrap();
    let alone = sing_run(Instrument::Voice(Voice::new(Singer::male())), steps).unwrap();
    assert_eq!(
        blended.len(),
        alone.len() + samples_for(ms(50), 8000) as usize
    );
    assert!(blended.iter().all(|s| s.is_finite()));
    assert_ne!(blended[..alone.len()], alone[..]);
    assert_eq!(
        sing_run(among, vec![Step::rest(ms(10))]).unwrap(),
        vec![0.0; 80]
    );
}

fn render(note: Note, rate: u32) -> Result<Vec<f32>, Error> {
    Renderer::new(rate)
        .unwrap()
        .render(&Sound::Note(note))
        .map(|samples| samples.samples)
}

fn sung(voice: Voice, hz: f64, ms: i64) -> Note {
    Note::new(Instrument::Voice(voice), hz, Micros::from_millis(ms))
}

/// The singer at each low or each high end of the box it is tested over.
fn cornered(singer: Singer, high: bool) -> Singer {
    let ends = |low: f64, top: f64| if high { top } else { low };
    let singer = Singer {
        closing: ends(0.05, 0.375),
        h1_boost_db: ends(-12.0, 12.0),
        ..singer
    };
    singer
        .formant_scale(ends(0.8, 1.25))
        .f2_scale(ends(0.7, 1.2))
        .tilt_db(ends(-12.0, 12.0))
        .breath(ends(0.0, 3.0))
        .vibrato_rate(ends(3.0, 8.0))
        .vibrato_depth(ends(0.0, 140.0))
        .attack(Micros::from_millis(ends(5.0, 300.0) as i64))
}

/// Refuses what it does not sing, then a bad vibrato, singer, vowel,
/// approach, a tongued onset, pitch and length, each before those after
/// it.
#[test]
fn refuses_in_order() {
    let unsupported = |what| Error::Unsupported {
        instrument: InstrumentKind::Voice,
        what,
    };
    let bad_vowel = Phone::Vowel(Vowel::Formants(VowelFormants::new(900.0, 800.0)));
    let worst = Voice::new(Singer::male().breath(4.0))
        .vibrato(1.5)
        .phone(bad_vowel)
        .approach_for(Micros(-1));
    let tongued = |voice: &Voice| {
        let note = sung(voice.clone(), 0.5, 0).onset(Onset::Tongued {
            attack_fraction: 2.0,
        });
        render(note, 8000)
    };
    let chord = Chord::new(Instrument::Voice(worst.clone()), vec![220.0], Micros(0));
    assert_eq!(
        Renderer::new(8000).unwrap().render(&Sound::Chord(chord)),
        Err(unsupported(Capability::Chord))
    );
    let note = |voice: &Voice| render(sung(voice.clone(), 0.5, 0), 8000);
    assert_eq!(note(&worst), Err(Error::InvalidVibrato { vibrato: 1.5 }));
    assert_eq!(tongued(&worst), Err(Error::InvalidVibrato { vibrato: 1.5 }));
    let worst = worst.vibrato(f64::NAN);
    assert!(matches!(note(&worst), Err(Error::InvalidVibrato { .. })));
    let worst = worst.vibrato(0.0);
    assert_eq!(note(&worst), Err(Error::InvalidSinger { field: "breath" }));
    let worst = worst.singer(Singer::male());
    assert_eq!(note(&worst), Err(Error::InvalidVowel { at: None }));
    let worst = worst.phone(Vowel::A);
    assert_eq!(
        note(&worst),
        Err(Error::InvalidApproach {
            approach: Micros(-1)
        })
    );
    let worst = worst.approach_for(Micros(0));
    assert_eq!(tongued(&worst), Err(unsupported(Capability::Tongued)));
    assert_eq!(note(&worst), Err(Error::InvalidPitch { hz: 0.5, at: None }));
    let length = render(sung(worst, 220.0, 0), 8000);
    assert_eq!(
        length,
        Err(Error::InvalidLength {
            length: Micros(0),
            at: None
        })
    );
}

fn sing_run(instrument: Instrument, steps: Vec<Step>) -> Result<Vec<f32>, Error> {
    Renderer::new(8000)
        .unwrap()
        .render(&Sound::Run(Run::new(instrument, steps)))
        .map(|samples| samples.samples)
}

/// A run is refused for its voice first, then for each step's phone (a
/// hum, a vowel the voice cannot sing, or any while it hums; the first such
/// step's error wins), then step by step; a hum on a step, also on a voice
/// that hums, a tongued step and a phone on another instrument's step are
/// unsupported.
#[test]
fn refuses_runs_in_order() {
    let unsupported = |instrument, what| Error::Unsupported { instrument, what };
    let voice = Voice::new(Singer::male());
    let run = |voice: &Voice, steps| sing_run(Instrument::Voice(voice.clone()), steps);
    let ms = Micros::from_millis;
    let bad = Vowel::Formants(VowelFormants::new(900.0, 800.0));
    let worst = || {
        vec![
            Step::joined(
                10.0,
                Micros(0),
                Join::Onset(Onset::Tongued {
                    attack_fraction: 0.5,
                }),
            ),
            Step::sung(220.0, ms(100), Join::Auto, bad),
        ]
    };
    assert_eq!(
        run(&voice.clone().vibrato(2.0), worst()),
        Err(Error::InvalidVibrato { vibrato: 2.0 })
    );
    assert_eq!(
        run(&voice, worst()),
        Err(Error::InvalidVowel { at: Some(1) })
    );
    let mut steps = worst();
    steps[1] = Step::note(220.0, ms(100));
    steps[0] = Step::joined(
        220.0,
        ms(100),
        Join::Onset(Onset::Tongued {
            attack_fraction: 0.5,
        }),
    );
    assert_eq!(
        run(&voice, steps),
        Err(unsupported(InstrumentKind::Voice, Capability::Tongued))
    );
    let sung = vec![
        Step::note(220.0, ms(100)),
        Step::sung(247.0, ms(100), Join::Auto, Vowel::O),
    ];
    assert!(run(&voice, sung.clone()).is_ok());
    assert_eq!(
        run(&voice.clone().phone(Phone::Hum), sung.clone()),
        Err(unsupported(InstrumentKind::Voice, Capability::Phone))
    );
    let mut hummed = worst();
    hummed[0] = Step::sung(220.0, ms(100), Join::Auto, Phone::Hum);
    assert_eq!(
        run(&voice, hummed.clone()),
        Err(unsupported(InstrumentKind::Voice, Capability::Phone))
    );
    let humming = voice.clone().phone(Phone::Hum);
    assert_eq!(
        run(&humming, hummed),
        Err(unsupported(InstrumentKind::Voice, Capability::Phone))
    );
    let hum_after_bad = vec![
        Step::sung(220.0, ms(100), Join::Auto, bad),
        Step::sung(247.0, ms(100), Join::Auto, Phone::Hum),
    ];
    assert_eq!(
        run(&voice, hum_after_bad),
        Err(Error::InvalidVowel { at: Some(0) })
    );
    assert_eq!(
        sing_run(Instrument::Flute(Flute::default()), sung),
        Err(unsupported(InstrumentKind::Flute, Capability::Phone))
    );
}

/// A slur sings as `Auto` does onto another pitch; a run sings a line at
/// note loudness, as long as its steps, a seed other than 0 another take;
/// rests only are silence.
#[test]
fn sings_runs_as_lines() {
    let voice = Instrument::Voice(Voice::new(Singer::female()));
    let ms = Micros::from_millis;
    let line = |join| {
        vec![
            Step::note(440.0, ms(200)),
            Step::joined(493.88, ms(200), join),
            Step::rest(ms(100)),
            Step::note(493.88, ms(150)),
            Step::note(493.88, ms(150)),
        ]
    };
    let sung = sing_run(voice.clone(), line(Join::Auto)).unwrap();
    assert_eq!(sing_run(voice.clone(), line(Join::Slur)).unwrap(), sung);
    assert_eq!(sung.len(), samples_for(ms(800), 8000) as usize);
    assert!(sung.iter().all(|s| s.is_finite()));
    let rest = (samples_for(ms(400), 8000) + 1) as usize..samples_for(ms(500), 8000) as usize;
    assert!(sung[rest].iter().all(|&s| s == 0.0));
    let taken = Renderer::new(8000)
        .unwrap()
        .render(&Sound::Run(
            Run::new(voice.clone(), line(Join::Auto)).seed(5),
        ))
        .unwrap()
        .samples;
    assert_eq!(taken.len(), sung.len());
    assert_ne!(taken, sung);
    assert_eq!(
        sing_run(voice, vec![Step::rest(ms(10))]).unwrap(),
        vec![0.0; 80]
    );
}

/// A line mixing named vowels and formants given sings without the high
/// band, whole.
#[test]
fn sings_mixed_vowels_without_the_high_band() {
    let ms = Micros::from_millis;
    let sing = |high_band| {
        let voice = Voice::new(Singer::female()).__high_band(high_band);
        let steps = vec![
            Step::note(523.25, ms(200)),
            Step::sung(
                659.26,
                ms(200),
                Join::Auto,
                Vowel::Formants(VowelFormants::new(600.0, 1600.0)),
            ),
        ];
        Renderer::new(44_100)
            .unwrap()
            .render(&Sound::Run(Run::new(Instrument::Voice(voice), steps)))
            .unwrap()
            .samples
    };
    assert_eq!(sing(true), sing(false));
}

/// Names the first field of a singer outside its box, NaN outside too.
#[test]
fn refuses_singers_outside_the_box() {
    type Change = fn(Singer) -> Singer;
    let outside: [(&str, Change); 8] = [
        ("formant_scale", |s| s.formant_scale(1.26)),
        ("f2_scale", |s| s.f2_scale(0.69)),
        ("tilt_db", |s| s.tilt_db(f64::NAN)),
        ("breath", |s| s.breath(-0.1)),
        ("vibrato_rate", |s| s.vibrato_rate(8.5)),
        ("vibrato_depth", |s| s.vibrato_depth(141.0)),
        ("attack", |s| s.attack(Micros::from_millis(4))),
        ("attack", |s| s.attack(Micros::from_millis(301))),
    ];
    for (field, change) in outside {
        let voice = Voice::new(change(Singer::female()));
        assert_eq!(
            render(sung(voice, 440.0, 100), 8000),
            Err(Error::InvalidSinger { field }),
            "{field}"
        );
    }
}

/// Formants outside 50 Hz to 10 kHz, not rising (to the F3 given or the
/// singer's) or NaN are refused.
#[test]
fn refuses_vowels_outside_the_box() {
    let bad = [
        VowelFormants::new(49.0, 800.0),
        VowelFormants::new(500.0, 500.0),
        VowelFormants::new(500.0, 10_001.0),
        VowelFormants::new(f64::NAN, 800.0),
        VowelFormants::new(500.0, 1500.0).f3(1500.0),
        VowelFormants::new(500.0, 1500.0).f3(f64::INFINITY),
        VowelFormants::new(500.0, 3500.0),
    ];
    for formants in bad {
        let voice = Voice::new(Singer::male()).phone(Vowel::Formants(formants));
        assert_eq!(
            render(sung(voice, 220.0, 100), 8000),
            Err(Error::InvalidVowel { at: None }),
            "{formants:?}"
        );
    }
    let scaled = [
        Voice::new(Singer::female().f2_scale(1.2))
            .phone(Vowel::I)
            .vowel_set(VowelSet::Classical),
        Voice::new(Singer::male().f2_scale(0.7))
            .phone(Vowel::Formants(VowelFormants::new(500.0, 600.0).f3(2500.0))),
    ];
    for voice in scaled {
        assert_eq!(
            render(sung(voice.clone(), 220.0, 100), 8000).err(),
            Some(Error::InvalidVowel { at: None }),
            "{voice:?}"
        );
    }
}

/// Sings from 1 Hz to below 6 kHz, or 0.45 of the rate it renders at.
#[test]
fn sings_up_to_its_limit() {
    for (singer, low) in [(Singer::male(), 24), (Singer::female(), 41)] {
        assert_eq!(singer.compass(), low..=89);
        let voice = Voice::new(singer);
        for (rate, limit) in [(8000, 3600.0), (16_000, 6000.0), (48_000, 6000.0)] {
            for hz in [1.0, 28.98, 75.0, 1523.9, f64::next_down(limit)] {
                let samples = render(sung(voice.clone(), hz, 200), rate).unwrap();
                assert!(sounds(&samples), "{rate} {hz}");
            }
            for hz in [f64::next_down(1.0), limit] {
                let got = render(sung(voice.clone(), hz, 200), rate);
                assert_eq!(got, Err(Error::InvalidPitch { hz, at: None }));
            }
        }
    }
}

/// Whether `samples` are finite, at most −1 dBFS and not silent.
fn sounds(samples: &[f32]) -> bool {
    samples.iter().all(|s| s.is_finite() && s.abs() <= 0.8913)
        && samples.iter().any(|s| s.abs() > 0.05)
}

/// Lines leap between the ends of what a voice sings and stay finite.
#[test]
fn sings_the_widest_leaps() {
    let ms = Micros::from_millis;
    for (rate, limit) in [(8000, 3600.0), (44_100, 6000.0)] {
        let top = f64::next_down(limit);
        for singer in [Singer::male(), Singer::female()] {
            for blend in [VoiceBlend::Alone, VoiceBlend::Among] {
                for phone in [Vowel::I.into(), Phone::Hum] {
                    for seed in [0, 3] {
                        let voice = Voice::new(singer.clone()).phone(phone).blend(blend);
                        let steps = [1.0, top, 30.0, top, top]
                            .map(|hz| Step::note(hz, ms(150)))
                            .to_vec();
                        let run = Run::new(Instrument::Voice(voice), steps).seed(seed);
                        let samples = Renderer::new(rate)
                            .unwrap()
                            .render(&Sound::Run(run))
                            .unwrap()
                            .samples;
                        assert!(sounds(&samples), "{rate} {blend:?} {phone:?} {seed}");
                    }
                }
            }
        }
    }
}

/// At the ends of the singer's box and of its compass, with the hum and
/// with the high band: finite, at most −1 dBFS, as long as asked within a
/// sample (the half rate's doubling).
#[test]
fn sings_the_box() {
    for base in [Singer::male(), Singer::female()] {
        let compass = base.compass();
        for high in [false, true] {
            let singer = cornered(base.clone(), high);
            for key in [*compass.start(), *compass.end()] {
                for phone in [Vowel::E.into(), Phone::Hum] {
                    let voice = Voice::new(singer.clone()).phone(phone).__high_band(true);
                    let hz = hz_of(f64::from(key));
                    let samples = render(sung(voice, hz, 300), 32_000).unwrap();
                    let length = samples_for(Micros::from_millis(300), 32_000) as usize;
                    assert!(samples.len().abs_diff(length) <= 1, "{singer:?} {key}");
                    assert!(
                        samples.iter().all(|s| s.is_finite() && s.abs() <= 0.89),
                        "{singer:?} {key} {phone:?}"
                    );
                }
            }
        }
    }
}

/// Seed 0 starts at once; another seed's take starts up to 40 ms late,
/// sounding otherwise, still ending at the note's length (within a
/// sample at 8 kHz), and is silent if the note ends first (50 ms longer
/// among others).
#[test]
fn starts_each_take_as_drawn() {
    let voice = Voice::new(Singer::female());
    let first_sound = |samples: &[f32]| samples.iter().position(|&s| s != 0.0).unwrap();
    let alone = render(sung(voice.clone(), 440.0, 300), 8000).unwrap();
    assert!(first_sound(&alone) <= 1);
    for seed in [1_u64, u64::MAX] {
        let late = Take::of(seed as i64).late;
        assert!((1..=40_000).contains(&late.0), "{seed}");
        let lead = samples_for(late, 8000) as usize;
        let taken = render(sung(voice.clone(), 440.0, 300).seed(seed), 8000).unwrap();
        assert!((lead..=lead + 1).contains(&first_sound(&taken)), "{seed}");
        assert!(taken.len().abs_diff(alone.len()) <= 1, "{seed}");
        assert_ne!(taken, alone);
    }
    let seed = (1..).find(|&seed| Take::of(seed).late.0 > 20_000).unwrap();
    let silent = render(sung(voice.clone(), 440.0, 20).seed(seed as u64), 8000).unwrap();
    assert_eq!(silent, vec![0.0; 160]);
    let among = voice.blend(VoiceBlend::Among);
    let silent = render(sung(among, 440.0, 20).seed(seed as u64), 8000).unwrap();
    assert_eq!(silent, vec![0.0; 160 + 400]);
}

/// The singer's vibrato rate alone, else moved by at most 0.3 Hz.
#[test]
fn swings_at_the_take_rate() {
    for own in [5.0, 5.5] {
        let singer = Singer::male().vibrato_rate(own);
        assert_eq!(Take::of(0).vibrato_rate_of(&singer), own);
        for seed in [1, 2, -1] {
            let rate = Take::of(seed).vibrato_rate_of(&singer);
            assert!(rate != own && (rate - own).abs() <= 0.3 + 1e-12);
        }
    }
}

/// Takes start their vibrato all over its cycle, seed 0 on the pitch.
#[test]
fn starts_the_swing_anywhere() {
    assert_eq!(Take::of(0).swing_from, 0.0);
    let from: Vec<f64> = (1..400).map(|seed| Take::of(seed).swing_from).collect();
    for quarter in 0..4 {
        let low = f64::from(quarter) / 4.0;
        let here = from
            .iter()
            .filter(|&&at| (low..low + 0.25).contains(&at))
            .count();
        assert!((60..140).contains(&here), "{quarter} {here}");
    }
}

/// Alone a take moves the singer's depth by at most its spread, up to 140
/// cents; seed 0 and voices among others keep it.
#[test]
fn swings_as_deep_as_the_take() {
    let voice = |cents| Voice::new(Singer::male().vibrato_depth(cents));
    let depth = |seed, voice: &Voice| Take::of(seed).vibrato_depth_of(voice, 0.35);
    assert_eq!(depth(0, &voice(80.0)), 80.0);
    let taken: Vec<f64> = (1..50).map(|seed| depth(seed, &voice(80.0))).collect();
    assert!(taken.iter().all(|cents| (52.0..=108.0).contains(cents)));
    assert!(taken.iter().any(|&cents| cents < 70.0) && taken.iter().any(|&cents| cents > 90.0));
    assert!((1..50).all(|seed| depth(seed, &voice(140.0)) <= 140.0));
    for blend in [VoiceBlend::Lead, VoiceBlend::Among] {
        assert_eq!(depth(1, &voice(80.0).blend(blend)), 80.0);
    }
}

/// Personas stay in the box, around the singer they start from, keep its
/// breath and attack, and sing every vowel over their compass.
#[test]
fn draws_personas_in_the_box() {
    for base in [Singer::male(), Singer::female()] {
        let base = base.breath(1.5).attack(Micros::from_millis(90));
        let all: Vec<Singer> = (0..500).map(|seed| base.clone().persona(seed)).collect();
        let mean = |of: fn(&Singer) -> f64| all.iter().map(of).sum::<f64>() / 500.0;
        let spread = base.kind().spread.formant_scale;
        assert!((mean(|s| s.formant_scale) - 1.0).abs() < 0.02);
        assert!(
            all.iter()
                .all(|s| (s.formant_scale - 1.0).abs() <= 2.0 * spread + 1e-12)
        );
        assert!((mean(|s| s.tilt_db)).abs() < 0.5);
        assert!((mean(|s| s.vibrato_rate) - 5.5).abs() < 0.1);
        assert!((mean(|s| s.vibrato_depth) - 85.0).abs() < 5.0);
        for (seed, singer) in all.iter().enumerate() {
            assert_eq!(singer.outside(), None, "{singer:?}");
            assert_eq!(singer, &base.clone().persona(seed as u64));
            assert_eq!(
                (singer.breath, singer.attack),
                (1.5, Micros::from_millis(90))
            );
        }
        assert_ne!(all[0], all[1]);
        for singer in &all[..60] {
            for set in [VowelSet::Classical, VowelSet::Contemporary] {
                for vowel in [Vowel::A, Vowel::E, Vowel::I, Vowel::O, Vowel::U] {
                    for key in [*singer.compass().start(), 69, *singer.compass().end()] {
                        let voice = Voice::new(singer.clone()).phone(vowel).vowel_set(set);
                        let note = sung(voice, hz_of(f64::from(key)), 30);
                        assert!(render(note, 8000).is_ok(), "{singer:?} {vowel:?} {key}");
                    }
                }
            }
        }
    }
}

/// Personas do not gather at the limits, and a singer at the edge of the
/// box, or out of it, still gives one.
#[test]
fn draws_past_the_limits_again() {
    for base in [Singer::male(), Singer::female()] {
        let all: Vec<Singer> = (0..2000).map(|seed| base.clone().persona(seed)).collect();
        let at = |of: fn(&Singer) -> f64, limit: f64| all.iter().filter(|s| of(s) == limit).count();
        assert_eq!(at(|s| s.vibrato_rate, 4.8), 0);
        assert_eq!(
            at(|s| s.vibrato_depth, 30.0) + at(|s| s.vibrato_depth, 140.0),
            0
        );
        assert_eq!(at(|s| s.closing, 0.05) + at(|s| s.closing, 0.375), 0);
        let edge = base.formant_scale(0.8).tilt_db(-12.0);
        assert!((0..200).all(|seed| edge.clone().persona(seed).outside().is_none()));
        for (field, odd) in [
            ("formant_scale", edge.clone().formant_scale(f64::NAN)),
            ("f2_scale", edge.clone().f2_scale(f64::NAN)),
            ("tilt_db", edge.clone().tilt_db(f64::NAN)),
        ] {
            assert_eq!(odd.persona(1).outside(), Some(field));
        }
    }
}

/// Where the formants lie at the end of the box or below it, the F2 scale is
/// lowered from the box's end on, not for every draw.
#[test]
fn keeps_the_f2_of_the_lowest_formants() {
    for scale in [0.8, 0.0] {
        let man = Singer::male().formant_scale(scale);
        let mean = (0..500)
            .map(|seed| man.clone().persona(seed).f2_scale)
            .sum::<f64>()
            / 500.0;
        assert!((0.96..1.0).contains(&mean), "{scale} {mean}");
    }
}

/// The higher a man's formants above their middle, the lower his F2 scale,
/// so F2 rises half as far; a woman's stays.
#[test]
fn lowers_the_f2_of_high_formants() {
    let mean = |men: &[Singer]| men.iter().map(|s| s.f2_scale).sum::<f64>() / men.len() as f64;
    let all = (0..2000).map(|seed| Singer::male().persona(seed));
    let (high, low): (Vec<_>, Vec<_>) = all.partition(|s| s.formant_scale > 1.0);
    assert!((mean(&low) - 1.0).abs() < 0.005);
    assert!((0.965..0.985).contains(&mean(&high)), "{}", mean(&high));
    assert!((0..200).all(|seed| Singer::female().persona(seed).f2_scale == 1.0));
}

/// The types' middles and ranges rise from bass to tenor and from alto to
/// soprano; their personas lie around them, in the box, and sing every
/// vowel over the type's range.
#[test]
fn draws_personas_of_a_type() {
    let middles = [0.90 / 0.93, 1.0, 0.96 / 0.93, 0.965, 0.98, 1.0];
    for (voice_type, middle) in VoiceType::ALL.into_iter().zip(middles) {
        let singer = voice_type.singer();
        assert_eq!(singer.formant_scale, middle);
        let (range, compass) = (voice_type.range(), singer.compass());
        assert!(compass.contains(range.start()) && compass.contains(range.end()));
        let all: Vec<Singer> = (0..500).map(|seed| singer.clone().persona(seed)).collect();
        let mean = all.iter().map(|s| s.formant_scale).sum::<f64>() / 500.0;
        assert!((mean - middle).abs() < 0.01, "{voice_type:?} {mean}");
        assert!(all.iter().all(|s| s.outside().is_none()));
        for singer in &all[..60] {
            for vowel in [Vowel::A, Vowel::E, Vowel::I, Vowel::O, Vowel::U] {
                for key in [*range.start(), *range.end()] {
                    let voice = Voice::new(singer.clone()).phone(vowel);
                    let note = sung(voice, hz_of(f64::from(key)), 30);
                    assert!(render(note, 8000).is_ok(), "{singer:?} {vowel:?} {key}");
                }
            }
        }
    }
    for types in VoiceType::ALL.windows(2) {
        assert!(types[0].range().start() < types[1].range().start());
        assert!(types[0].range().end() < types[1].range().end());
    }
    assert_eq!(VoiceType::Baritone.singer(), Singer::male());
    assert_eq!(VoiceType::Soprano.singer(), Singer::female());
}

/// What sets a persona apart, in the order it is drawn.
fn traits(singer: &Singer) -> [f64; 7] {
    [
        singer.formant_scale,
        singer.f2_scale,
        singer.closing,
        singer.tilt_db,
        singer.h1_boost_db,
        singer.vibrato_rate,
        singer.vibrato_depth,
    ]
}

/// A seed gives the same singer as long as the voice's revision stays.
#[test]
fn keeps_its_personas_within_a_revision() {
    let now = revision(InstrumentKind::Voice);
    let drawn: Vec<(&str, u64, [f64; 7])> =
        [("male", Singer::male()), ("female", Singer::female())]
            .into_iter()
            .flat_map(|(name, base)| {
                (0..10)
                    .chain([u64::MAX])
                    .map(move |seed| (name, seed, traits(&base.clone().persona(seed))))
            })
            .collect();
    let same = fields(DRAWN).count() == drawn.len()
        && fields(DRAWN)
            .zip(&drawn)
            .all(|(line, (name, seed, traits))| {
                line[0] == now.to_string()
                    && line[1] == *name
                    && line[2] == seed.to_string()
                    && line[3..].len() == traits.len()
                    && line[3..]
                        .iter()
                        .zip(traits)
                        .all(|(kept, now)| (kept.parse::<f64>().unwrap() - now).abs() < 1e-9)
            });
    let written: String = drawn
        .iter()
        .map(|(name, seed, traits)| {
            let traits: Vec<String> = traits.iter().map(f64::to_string).collect();
            format!("{now} {name} {seed} {}\n", traits.join(" "))
        })
        .collect();
    assert!(
        same,
        "personas are drawn otherwise or the voice's revision changed: raise \
         revision(Voice) with them and write personas.txt anew, its \
         lines:\n{written}"
    );
}

/// Where one trait lies, or how often it is drawn again, moves no other.
#[test]
fn draws_each_trait_by_itself() {
    for base in [Singer::male(), Singer::female()] {
        let moved: [(Singer, &[usize]); 4] = [
            (base.clone().formant_scale(0.8), &[0, 1]),
            (base.clone().tilt_db(-12.0), &[3]),
            (base.clone().vibrato_rate(8.0), &[5]),
            (base.clone().vibrato_depth(140.0), &[6]),
        ];
        for seed in 0..500 {
            let plain = traits(&base.clone().persona(seed));
            for (singer, own) in &moved {
                let other = traits(&singer.clone().persona(seed));
                for k in (0..7).filter(|k| !own.contains(k)) {
                    assert_eq!(plain[k], other[k], "{seed} {own:?} {k}");
                }
            }
        }
    }
}

/// Personas swing around the vibrato set before them, as much for its size
/// as around the average one, and a singer without vibrato stays so.
#[test]
fn draws_personas_around_the_vibrato_set() {
    let man = Singer::male();
    for seed in 0..500 {
        let plain = man.clone().persona(seed);
        let small = man.clone().vibrato_depth(42.5).persona(seed);
        assert!((small.vibrato_depth - plain.vibrato_depth / 2.0).abs() < 1e-9);
        let slow = man.clone().vibrato_rate(5.0).persona(seed);
        assert!((slow.vibrato_rate - plain.vibrato_rate * 5.0 / 5.5).abs() < 1e-9);
        assert_eq!(
            man.clone().vibrato_depth(0.0).persona(seed).vibrato_depth,
            0.0
        );
        for (rate, depth) in [(3.0, 140.0), (8.0, 1.0), (0.0, -1.0), (99.0, 999.0)] {
            let edge = man.clone().vibrato_rate(rate).vibrato_depth(depth);
            assert_eq!(edge.persona(seed).outside(), None, "{rate} {depth} {seed}");
        }
    }
    for (field, odd) in [
        ("vibrato_rate", man.clone().vibrato_rate(f64::NAN)),
        ("vibrato_depth", man.vibrato_depth(f64::NAN)),
    ] {
        assert_eq!(odd.persona(1).outside(), Some(field));
    }
}

/// A man and a woman of one seed share no draws.
#[test]
fn draws_men_and_women_apart() {
    for seed in 0..100 {
        let (man, woman) = (Singer::male().persona(seed), Singer::female().persona(seed));
        assert_ne!(man.vibrato_depth, woman.vibrato_depth, "{seed}");
    }
}

/// The approach moves the mean pitch over the judged note by at most 1
/// cent, and none comes on a note shorter than 150 ms.
#[test]
fn keeps_the_approach_within_its_budget() {
    for ms in [149, 150, 300, 800, 5000] {
        let note = Micros::from_millis(ms);
        for seed in 0..4 {
            let onset = onset_for(261.63, note, seed, 1.0);
            let (cents, glide) = (onset.approach.cents.abs(), onset.approach.glide.0 as f64);
            assert!((50_000.0..=80_000.0).contains(&glide));
            assert!((0..=100_000).contains(&onset.vibrato_delay.0));
            if note < SHORTEST {
                assert_eq!(cents, 0.0);
                continue;
            }
            let judged = note.min(JUDGED).0 as f64;
            assert!(cents <= 30.0 && cents * glide / 2.0 <= judged * BUDGET / 2.0 + 1e-9);
            assert!(cents >= 15.0f64.min(BUDGET * judged / glide) - 1e-9);
        }
    }
}

/// A vowel's own F1 and F2 give its own F3; between vowels, one between
/// theirs.
#[test]
fn takes_the_third_formant_from_the_singer() {
    for kind in [&MALE, &FEMALE] {
        for set in [VowelSet::Classical, VowelSet::Contemporary] {
            let thirds: Vec<f64> = (0..5).map(|v| kind.formants_in(set, v)[2]).collect();
            for (vowel, &third) in thirds.iter().enumerate() {
                let own = kind.formants_in(set, vowel);
                assert_eq!(third_formant(kind, set, own[0], own[1]), third);
            }
            let between = third_formant(kind, set, 600.0, 1600.0);
            let low = thirds.iter().copied().fold(f64::INFINITY, f64::min);
            let high = thirds.iter().copied().fold(0.0, f64::max);
            assert!((low..=high).contains(&between), "{between}");
        }
    }
}

/// The average man sings the named vowels at 0.93 of the tables fitted, and
/// a vowel given by its formants as given; the average woman both as they
/// are.
#[test]
fn sings_the_average_singer_at_scale_1() {
    let first = |voice: Voice| sung_formants(&voice, voice.phone);
    let own = VowelFormants::new(500.0, 1500.0).f3(2500.0);
    for (singer, dart, middle) in [
        (Singer::male(), Base::TontrefferMale, 0.93),
        (Singer::female(), Base::TontrefferFemale, 1.0),
    ] {
        let given = Voice::new(singer.clone()).phone(Vowel::Formants(own));
        assert_eq!(first(given), [500.0, 1500.0, 2500.0]);
        for vowel in [Vowel::A, Vowel::E, Vowel::I, Vowel::O, Vowel::U] {
            let now = first(Voice::new(singer.clone()).phone(vowel));
            let table = first(Voice::new(Singer::of(dart)).phone(vowel));
            assert_eq!(now, table.map(|hz| middle * hz), "{vowel:?}");
        }
    }
}

const HASHES: &str = include_str!("hashes.txt");

const DRAWN: &str = include_str!("personas.txt");

/// The sounds [`HASHES`] keeps, by name, with their rate.
fn guarded() -> Vec<(&'static str, u32, Sound)> {
    let (male, female) = (Voice::new(Singer::male()), Voice::new(Singer::female()));
    let male_among = male.clone().blend(VoiceBlend::Among);
    let own = VowelFormants::new(600.0, 1600.0);
    let notes = vec![
        ("male-a", 22_050, sung(male.clone(), 130.81, 300)),
        (
            "female-hum-classical",
            22_050,
            sung(
                female
                    .clone()
                    .phone(Phone::Hum)
                    .vowel_set(VowelSet::Classical),
                440.0,
                300,
            ),
        ),
        (
            "male-formants-own-f3",
            22_050,
            sung(male.clone().phone(Vowel::Formants(own)), 200.0, 300),
        ),
        (
            "female-e-high-band",
            44_100,
            sung(
                female.clone().phone(Vowel::E).__high_band(true),
                659.26,
                300,
            ),
        ),
        (
            "male-box-high",
            22_050,
            sung(
                male.clone()
                    .singer(cornered(Singer::male(), true))
                    .phone(Vowel::O),
                300.0,
                300,
            ),
        ),
        (
            "female-u-seed-max",
            22_050,
            sung(female.clone().phone(Vowel::U), 392.0, 300).seed(u64::MAX),
        ),
        (
            "male-i-approach-200ms",
            22_050,
            sung(
                male.phone(Vowel::I).approach_for(Micros::from_millis(200)),
                164.81,
                400,
            ),
        ),
        (
            "female-a-vibrato-half",
            22_050,
            sung(female.clone().vibrato(0.5), 523.25, 400),
        ),
        (
            "female-o-lead",
            22_050,
            sung(
                female.clone().phone(Vowel::O).blend(VoiceBlend::Lead),
                587.33,
                300,
            ),
        ),
        (
            "female-a-held",
            22_050,
            sung(female.clone(), 261.63, 2500).seed(3),
        ),
        (
            "female-a-lead-room-redrawn",
            22_050,
            sung(female.clone().blend(VoiceBlend::Lead), 493.88, 300),
        ),
        (
            "male-a-among-seed",
            22_050,
            sung(male_among.clone(), 146.83, 300).seed(14_683),
        ),
        (
            "male-persona-1",
            22_050,
            sung(Voice::new(Singer::male().persona(1)), 146.83, 300),
        ),
        (
            "female-persona-2-e",
            22_050,
            sung(
                Voice::new(Singer::female().persona(2)).phone(Vowel::E),
                440.0,
                300,
            ),
        ),
        (
            "tenor-little-vibrato-persona-4-breathy",
            22_050,
            sung(
                Voice::new(
                    VoiceType::Tenor
                        .singer()
                        .vibrato_depth(40.0)
                        .persona(4)
                        .breath(1.5),
                ),
                261.63,
                400,
            ),
        ),
    ];
    let ms = Micros::from_millis;
    let runs = vec![
        (
            "male-run-vowels-rest-repeat",
            22_050,
            Run::new(
                Instrument::Voice(Voice::new(Singer::male())),
                vec![
                    Step::note(130.81, ms(300)),
                    Step::sung(164.81, ms(300), Join::Auto, Vowel::O),
                    Step::rest(ms(100)),
                    Step::note(164.81, ms(200)),
                    Step::note(164.81, ms(200)),
                ],
            ),
        ),
        (
            "female-run-high-band-seed-7",
            22_050,
            Run::new(
                Instrument::Voice(Voice::new(Singer::female()).__high_band(true)),
                vec![
                    Step::note(523.25, ms(250)),
                    Step::sung(698.46, ms(250), Join::Auto, Vowel::E),
                    Step::sung(587.33, ms(300), Join::Onset(Onset::Natural), Vowel::I),
                ],
            )
            .seed(7),
        ),
        (
            "male-run-among-seed-3",
            22_050,
            Run::new(
                Instrument::Voice(male_among),
                vec![
                    Step::note(130.81, ms(250)),
                    Step::sung(146.83, ms(250), Join::Auto, Vowel::E),
                    Step::rest(ms(100)),
                    Step::note(146.83, ms(200)),
                ],
            )
            .seed(3),
        ),
    ];
    notes
        .into_iter()
        .map(|(name, rate, note)| (name, rate, Sound::Note(note)))
        .chain(
            runs.into_iter()
                .map(|(name, rate, run)| (name, rate, Sound::Run(run))),
        )
        .collect()
}

/// The revision guard: chiff's own sound of each guarded sound, hashed on
/// the fixtures' platform, changes only with [`revision`] of the voice,
/// and with it the file is written anew.
#[test]
fn keeps_its_sound_within_a_revision() {
    if !BIT_EXACT {
        return;
    }
    let now = revision(InstrumentKind::Voice);
    let written: String = guarded()
        .into_iter()
        .map(|(name, rate, sound)| {
            let samples = Renderer::new(rate).unwrap().render(&sound).unwrap().samples;
            format!("{now} {name} {:016x}\n", fnv(&samples))
        })
        .collect();
    let kept: String = fields(HASHES).map(|line| line.join(" ") + "\n").collect();
    assert!(
        kept == written,
        "the voice sounds otherwise or its revision changed: raise revision(Voice) \
         with its sound and write hashes.txt anew, its lines:\n{written}"
    );
}
