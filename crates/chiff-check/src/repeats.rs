//! A key struck twice in succession, on every instrument and in every way it
//! plays two notes: what is wrong where the second takes over from the first.

use chiff::{
    Capability, Cello, Clarinet, Claves, Event, Flute, Guitar, GuitarKind, Harp, HarpKind,
    Harpsichord, Instrument, InstrumentKind, Join, Lead, Metronome, Micros, NoteEnd, Onset, Organ,
    Part, Piano, PianoKind, Pitch, PlainTone, Registration, Renderer, Run, Session, Singer, Sound,
    Step, Style, Timeline, Track, TrackHit, TrackNote, Voice,
};

use crate::faults::{CLICK, db, rms, sharpest_click};

const RATE: u32 = 48_000;

/// Samples in 1 ms.
const MS: usize = RATE as usize / 1000;

/// From the first stroke to the second, in ms: faster than most can play, a
/// quick repeat, a calm one.
const APART: [i64; 3] = [90, 180, 500];

/// How long the second note is held, in ms.
const LENGTH: i64 = 500;

/// How far below both notes the sound counts as gone, in dB.
const GONE_DB: f64 = 30.0;

/// Every instrument, in the kinds that sound of their own, and the keys struck.
fn instruments() -> Vec<(&'static str, Instrument, Vec<u8>)> {
    let voice = |singer| Instrument::Voice(Voice::new(singer));
    let harp = |kind| Instrument::Harp(Harp::default().kind(kind));
    let piano = |kind| Instrument::Piano(Piano::default().kind(kind));
    let guitar = |kind| Instrument::Guitar(Guitar::default().kind(kind));
    let organ = Organ::default().registration(Registration::LIGHT);
    vec![
        (
            "plain tone",
            Instrument::PlainTone(PlainTone::default()),
            vec![36, 60, 84],
        ),
        ("piano", piano(PianoKind::Grand), vec![28, 52, 64, 76, 96]),
        ("upright", piano(PianoKind::Upright), vec![28, 52, 76, 96]),
        ("harp", harp(HarpKind::Concert), vec![36, 60, 84]),
        ("folk harp", harp(HarpKind::Folk), vec![40, 60, 84]),
        (
            "harpsichord",
            Instrument::Harpsichord(Harpsichord::default()),
            vec![36, 60, 64, 84],
        ),
        ("steel", guitar(GuitarKind::FlatTop), vec![40, 60, 80]),
        ("nylon", guitar(GuitarKind::Classical), vec![40, 60, 80]),
        ("arch-top", guitar(GuitarKind::ArchTop), vec![40, 60, 80]),
        (
            "flute",
            Instrument::Flute(Flute::default()),
            vec![50, 72, 94],
        ),
        (
            "clarinet",
            Instrument::Clarinet(Clarinet::default()),
            vec![40, 60, 84],
        ),
        (
            "cello",
            Instrument::Cello(Cello::default()),
            vec![38, 45, 52, 59, 73],
        ),
        ("organ", Instrument::Organ(organ), vec![36, 60, 84]),
        ("claves", Instrument::Claves(Claves::default()), vec![100]),
        (
            "metronome",
            Instrument::Metronome(Metronome::default()),
            vec![100],
        ),
        ("male voice", voice(Singer::male()), vec![43, 52, 62]),
        ("female voice", voice(Singer::female()), vec![55, 67, 77]),
    ]
}

/// A way of playing one note after another.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    Track(Kind, NoteEnd),
    /// A track of one whose pedal stays down.
    Pedal,
    /// [`Sound::Run`], each note started anew.
    Run,
    Hits,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Melody,
    Led,
    Blocks,
    Strums,
}

fn ways(instrument: &Instrument) -> Vec<Way> {
    let mut ways = Vec::new();
    for (kind, needs) in [
        (Kind::Melody, Capability::Melody),
        (Kind::Led, Capability::Harmony),
        (Kind::Blocks, Capability::Harmony),
        (Kind::Strums, Capability::Strums),
    ] {
        if instrument.supports(needs) {
            ways.extend([NoteEnd::Release, NoteEnd::Fade].map(|end| Way::Track(kind, end)));
        }
    }
    if instrument.kind() == InstrumentKind::Piano {
        ways.push(Way::Pedal);
    }
    if instrument.supports(Capability::Run) {
        ways.push(Way::Run);
    }
    if instrument.supports(Capability::Hit) {
        ways.push(Way::Hits);
    }
    ways
}

fn ms(ms: i64) -> Micros {
    Micros::from_millis(ms)
}

fn hz(key: u8) -> f64 {
    440.0 * ((f64::from(key) - 69.0) / 12.0).exp2()
}

/// Plays `key` at each `(start, length)` in ms, one after another, from 0 on.
fn play(
    sounds: &mut Timeline,
    instrument: &Instrument,
    way: Way,
    key: u8,
    seed: u64,
    notes: &[(i64, i64)],
) -> Vec<f64> {
    let event = |&(start, length): &(i64, i64)| match way {
        Way::Hits => Event::Hit(TrackHit::new(ms(start))),
        _ => Event::Note(TrackNote::new(Pitch::Key(key), ms(start), ms(length))),
    };
    let (style, end) = match way {
        Way::Run => {
            let anew = Join::Onset(Onset::Natural);
            let step = |&(_, length): &(i64, i64)| Step::joined(hz(key), ms(length), anew);
            let run = Run::new(instrument.clone(), notes.iter().map(step).collect());
            let mut renderer = Renderer::new(RATE).unwrap().with_data(chiff_organ::data());
            let played = renderer.render(&Sound::Run(run.seed(seed))).unwrap();
            let before = notes[0].0 as usize * MS;
            let samples = played.samples[played.lead_in..].iter();
            let samples = samples.map(|&x| f64::from(x));
            return std::iter::repeat_n(0.0, before).chain(samples).collect();
        }
        Way::Hits => (Style::Hits, NoteEnd::default()),
        Way::Pedal => (Style::Melody, NoteEnd::Release),
        Way::Track(Kind::Melody, end) => (Style::Melody, end),
        Way::Track(Kind::Led, end) => (Style::Harmony(Lead::Highest), end),
        Way::Track(Kind::Blocks, end) => (Style::Harmony(Lead::None), end),
        Way::Track(Kind::Strums, end) => (Style::Strums, end),
    };
    let mut track = Track::new(instrument.clone(), style, notes.iter().map(event).collect())
        .seed(seed)
        .note_end(end);
    if way == Way::Pedal {
        track = track.pedal(vec![(ms(0), ms(2_000))]);
    }
    let session = Session::new(RATE).unwrap().with_data(chiff_organ::data());
    // Notes in common are rendered once.
    let mut timeline = Timeline::sharing(sounds);
    timeline
        .add(Part::track(&session, &track).unwrap())
        .unwrap();
    while timeline.render_next(0).unwrap() {}
    let mut samples = vec![0.0; timeline.samples() as usize];
    timeline.mixer().fill(&mut samples);
    let samples = samples.split_off(timeline.lead_in() as usize);
    *sounds = timeline;
    samples.into_iter().map(f64::from).collect()
}

/// The RMS of `width` samples around `at`.
fn level(samples: &[f64], at: usize, width: usize) -> f64 {
    let from = at.saturating_sub(width / 2).min(samples.len());
    rms(&samples[from..(at + width / 2).min(samples.len())])
}

/// A key struck twice, and what each note would be without the other.
struct Struck {
    twice: Vec<f64>,
    /// The first note held on through the second stroke.
    held: Vec<f64>,
    /// The second note alone.
    alone: Vec<f64>,
    /// The sample of the second stroke: where that note is heard.
    again: usize,
    key: u8,
}

fn strike(instrument: &Instrument, way: Way, key: u8, seed: u64, apart: i64) -> Struck {
    let mut sounds = Timeline::new(RATE).unwrap().unlimited();
    let mut play = |notes: &[_]| play(&mut sounds, instrument, way, key, seed, notes);
    Struck {
        twice: play(&[(0, apart), (apart, LENGTH)]),
        held: play(&[(0, apart + LENGTH)]),
        alone: play(&[(apart, LENGTH)]),
        again: apart as usize * MS,
        key,
    }
}

/// What is heard where a key is struck again.
#[derive(Debug, Default)]
struct Heard {
    /// How far the sound falls below both the first note, had it been held,
    /// and the second, in dB.
    dip: f64,
    /// How many ms it lies [`GONE_DB`] below them.
    gone: f64,
    /// How much weaker or stronger the second note is than alone, in dB, over
    /// 250 ms.
    off: f64,
    /// The sharpest click around the second stroke, as [`sharpest_click`] has it.
    click: f64,
}

fn hear(struck: &Struck) -> Heard {
    let Struck {
        twice,
        held,
        alone,
        again,
        key,
    } = struck;
    let period = f64::from(RATE) / hz(*key);
    let width = ((1.5 * period) as usize).max(3 * MS);
    let second = (*again..again + 100 * MS)
        .step_by(MS)
        .map(|at| level(alone, at, width))
        .fold(0.0, f64::max);
    let mut heard = Heard::default();
    // From where the first note may be let go to where the second speaks.
    for at in (again / 3..again + 80 * MS).step_by(MS / 2) {
        let dip = db(level(held, at, width).min(second)) - db(level(twice, at, width));
        heard.dip = heard.dip.max(dip);
        if dip > GONE_DB {
            heard.gone += 0.5;
        }
    }
    let after = |s: &[f64]| db(rms(&s[*again..(again + 250 * MS).min(s.len())]));
    heard.off = (after(twice) - after(alone)).abs();
    let around = again.saturating_sub(100 * MS)..(again + 80 * MS).min(twice.len());
    heard.click = sharpest_click(&twice[around], f64::from(RATE));
    heard
}

/// What a repeat may sound like at most. The numbers in the comments are what
/// was measured when the limits were set.
struct Limits {
    dip: f64,
    gone: f64,
    off: f64,
}

/// A string rings into its next stroke: it may dip, never stop.
const RINGS: f64 = 15.0;

fn limits(kind: InstrumentKind, way: Way, apart: i64) -> Limits {
    use InstrumentKind as Is;
    use NoteEnd::{Fade, Release};
    let rings = |dip| (dip, 0.0);
    // Stops for a time before the repeat, meant to be heard as struck anew.
    let stops = |gone| (f64::INFINITY, gone);
    let (dip, gone) = match (kind, way) {
        // A stroke's fade ends where the next one's attack begins: 18.5.
        (Is::Harp, Way::Track(Kind::Strums, Fade)) => stops(22.0),
        // 10.4 and 8.6. Before their repeats were mended up to 44 and silence.
        (Is::Harp, _) | (Is::Harpsichord, Way::Track(_, Release)) => rings(RINGS),
        // Without a lead a faded note sounds on under the next: 4.8.
        (Is::Harpsichord | Is::Piano, Way::Track(Kind::Blocks, Fade)) => rings(RINGS),
        // Fades to nothing 50 ms before: 60, a guitar 66.
        (Is::PlainTone, _) | (Is::Harpsichord | Is::Piano, Way::Track(_, Fade)) => stops(65.0),
        (Is::Guitar, Way::Track(Kind::Melody | Kind::Led | Kind::Blocks, Fade)) => stops(72.0),
        // A strum fades out where the next one starts, before that speaks: 9.5, a
        // known hole held to what it is.
        (Is::Guitar, Way::Track(Kind::Strums, _)) => stops(12.0),
        // 6.8, and the guitar's high strings, damped soonest, 15.1. Before their
        // repeats were mended up to 57 and 69.
        (Is::Piano, _) => rings(RINGS),
        (Is::Guitar, _) => rings(18.0),
        // The tongue stops the breath: 20.5, in a run 33.5.
        (Is::Flute | Is::Clarinet, Way::Track(..)) => stops(23.0),
        (Is::Flute | Is::Clarinet, _) => stops(36.0),
        // The bow turns on the string: 25.
        (Is::Cello, _) => rings(29.0),
        // Half the first note is left out: 269 of 500.
        (Is::Organ, _) => stops(apart as f64 / 2.0 + 25.0),
        // Breaks its line: 88.
        (Is::Voice, _) => stops(95.0),
        // Each hit is whole and may be over before the next.
        (Is::Claves | Is::Metronome, _) => (f64::INFINITY, f64::INFINITY),
        _ => panic!("say how {kind:?} repeats a note, {way:?}"),
    };
    let off = match kind {
        // A bow's notes are phrased, and a note alone swells: 11.7.
        Is::Cello => 14.0,
        // Alone it starts as a phrase does, here it is tongued: 4.6 and 2.6.
        Is::Flute | Is::Clarinet => 6.0,
        // 1.5.
        _ => 3.0,
    };
    Limits { dip, gone, off }
}

/// What is wrong with a repeat that sounds as `heard`.
fn faults(heard: &Heard, limits: &Limits) -> Vec<String> {
    [
        ("dB of a dip", heard.dip, limits.dip),
        ("ms of a hole", heard.gone, limits.gone),
        ("dB off the note alone", heard.off, limits.off),
        ("click", heard.click, CLICK),
    ]
    .into_iter()
    .filter(|(_, got, limit)| got > limit)
    .map(|(what, got, limit)| format!("{what}: {got:.1}, over {limit}"))
    .collect()
}

/// What is wrong with the repeats of `instrument`, however it plays them.
fn broken(name: &str, instrument: &Instrument, keys: &[u8]) -> Vec<String> {
    let mut broken = Vec::new();
    for way in ways(instrument) {
        for apart in APART {
            let limits = limits(instrument.kind(), way, apart);
            for &key in keys {
                for seed in 0..2 {
                    let heard = hear(&strike(instrument, way, key, seed, apart));
                    let of = format!("{name}, {way:?}, key {key}, {apart} ms, seed {seed}");
                    let faults = faults(&heard, &limits).into_iter();
                    broken.extend(faults.map(|fault| format!("{of}: {fault}")));
                }
            }
        }
    }
    broken
}

/// No instrument breaks where a key is struck again, however its notes are
/// played, near or far apart.
#[test]
fn repeats_a_note_on_every_instrument() {
    let broken: Vec<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = instruments()
            .into_iter()
            .map(|(name, instrument, keys)| scope.spawn(move || broken(name, &instrument, &keys)))
            .collect();
        let of = threads.into_iter().map(|thread| thread.join().unwrap());
        of.flatten().collect()
    });
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

/// Every kind of instrument chiff has is struck above; [`InstrumentKind`] cannot be
/// matched in full from here, so they are read from the list of the interface.
#[test]
fn strikes_every_instrument() {
    let interface = include_str!("../../../doc/interface/chiff.rs");
    let (_, after) = interface.split_once("pub enum InstrumentKind {").unwrap();
    let (kinds, _) = after.split_once('}').unwrap();
    let struck: Vec<String> = instruments()
        .iter()
        .map(|(_, instrument, _)| format!("{:?}", instrument.kind()))
        .collect();
    for kind in kinds.split(',').map(str::trim).filter(|k| !k.is_empty()) {
        assert!(struck.iter().any(|s| s == kind), "{kind} is not struck");
    }
}

/// The faults there were, planted: holes and a cancelled note in a harpsichord's
/// repeat, a click in a flute's, as a bright pluck hides one. In the bass, where a
/// level is taken over 1.5 periods of up to 15 ms, a hole of 5 ms goes unheard.
#[test]
fn hears_a_broken_repeat() {
    let harpsichord = Instrument::Harpsichord(Harpsichord::default());
    let flute = Instrument::Flute(Flute::default());
    let way = Way::Track(Kind::Melody, NoteEnd::Release);
    type Plant = fn(&mut [f64], usize);
    let plants: [(&str, &Instrument, Plant); 4] = [
        ("a hole of 5 ms", &harpsichord, |s, at| {
            s[at..at + 5 * MS].fill(0.0)
        }),
        ("let go 50 ms early", &harpsichord, |s, at| {
            s[at - 50 * MS..at].fill(0.0)
        }),
        ("a note cancelled", &harpsichord, |s, at| {
            s[at..].iter_mut().for_each(|x| *x *= 0.5)
        }),
        ("a click", &flute, |s, at| s[at] += 0.1),
    ];
    for (name, instrument, plant) in plants {
        for key in [64, 84] {
            let limits = limits(instrument.kind(), way, 180);
            let mut struck = strike(instrument, way, key, 0, 180);
            assert_eq!(faults(&hear(&struck), &limits), [""; 0]);
            plant(&mut struck.twice, struck.again);
            let heard = hear(&struck);
            assert!(
                !faults(&heard, &limits).is_empty(),
                "{name}, {key}: {heard:?}"
            );
        }
    }
}
