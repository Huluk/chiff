//! Renders short pieces on the piano as written, with an improvised
//! expression, and with an improvised pedal too, for listening.
//!
//! cargo run --release -p chiff --example piano_expression -- DIR
//!
//! Writes PIECE-VERSION.wav (48 kHz, 32-bit float, mono) into DIR and
//! prints each version's clips and strengths. The notes are written
//! here from music in the public domain: Beethoven's Ode to Joy and Für
//! Elise, Mozart's sonata K. 545 and Greensleeves.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use chiff::{
    Event, Expression, Hand, Instrument, Lead, Micros, NoteEnd, Part, Pedal, Piano, Pitch, Session,
    Style, Timeline, Track, TrackNote,
};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

const RATE: u32 = 48_000;

/// Keys (none: a rest) and their length in beats.
type Voice = Vec<(Vec<u8>, f64)>;

struct Piece {
    name: &'static str,
    style: Style,
    /// Beats a minute, beats in a bar and before the first bar.
    bpm: f64,
    bar: f64,
    pickup: f64,
    /// The weight of a note by its place in the bar.
    weight: fn(f64) -> f64,
    upper: Voice,
    lower: Voice,
}

fn voice(text: &str) -> Voice {
    text.split_whitespace()
        .map(|note| {
            let (keys, beats) = note.split_once(':').expect("keys:beats");
            let keys = keys.split('+').filter(|k| *k != "r");
            let keys = keys.map(|k| k.parse().expect("a key")).collect();
            (keys, beats.parse().expect("beats"))
        })
        .collect()
}

fn on(at: f64, every: f64) -> bool {
    let x = at / every;
    (x - x.round()).abs() < 1e-6
}

fn four(at: f64) -> f64 {
    match at {
        _ if on(at, 4.0) => 1.0,
        _ if on(at, 2.0) => 0.5,
        _ if on(at, 1.0) => 0.3,
        _ if on(at, 0.5) => 0.15,
        _ => 0.08,
    }
}

fn three_eight(at: f64) -> f64 {
    match at {
        _ if on(at, 1.5) => 1.0,
        _ if on(at, 0.5) => 0.3,
        _ => 0.15,
    }
}

fn six_eight(at: f64) -> f64 {
    match at {
        _ if on(at, 3.0) => 1.0,
        _ if on(at, 1.5) => 0.5,
        _ if on(at, 0.5) => 0.3,
        _ => 0.15,
    }
}

fn pieces() -> Vec<Piece> {
    let ode = "64:1 64:1 65:1 67:1 67:1 65:1 64:1 62:1 60:1 60:1 62:1 64:1";
    let ode_upper = format!(
        "{ode} 64:1.5 62:.5 62:2 {ode} 62:1.5 60:.5 60:2 \
         62:1 62:1 64:1 60:1 62:1 64:.5 65:.5 64:1 60:1 \
         62:1 64:.5 65:.5 64:1 62:1 60:1 62:1 55:2 \
         {ode} 62:1.5 60:.5 60:2"
    );
    let (c, g, half) = ("48+52+55:4", "43+50+53:4", "43+50+53:2 48+52+55:2");
    let ode_lower = format!(
        "{c} {g} {c} {g} {c} {g} {c} {half} {g} {g} {g} 45+48+52:2 43+50+53:2 {c} {g} {c} {half}"
    );
    let alberti =
        |bass: u8, middle: u8, top: u8| format!("{bass}:.5 {top}:.5 {middle}:.5 {top}:.5 ");
    let c = alberti(60, 64, 67);
    let sonata = [
        c.clone(),
        c.clone(),
        alberti(62, 65, 67),
        c.clone(),
        alberti(60, 65, 69),
        c.clone(),
        alberti(59, 62, 67),
        c,
    ];
    let elise = "76:.25 75:.25 76:.25 71:.25 74:.25 72:.25";
    vec![
        Piece {
            name: "ode-to-joy",
            style: Style::Harmony(Lead::Highest),
            bpm: 126.0,
            bar: 4.0,
            pickup: 0.0,
            weight: four,
            upper: voice(&ode_upper),
            lower: voice(&ode_lower),
        },
        Piece {
            name: "sonata",
            style: Style::Harmony(Lead::Highest),
            bpm: 126.0,
            bar: 4.0,
            pickup: 0.0,
            weight: four,
            upper: voice(
                "72:2 76:1 79:1 71:1.5 72:.25 74:.25 72:1 r:1 \
                 81:2 79:1 84:1 79:1 77:.5 76:.25 77:.25 76:1 r:1",
            ),
            lower: voice(&sonata.concat()),
        },
        Piece {
            name: "fuer-elise",
            style: Style::Harmony(Lead::Highest),
            bpm: 66.0,
            bar: 1.5,
            pickup: 0.5,
            weight: three_eight,
            upper: voice(&format!(
                "76:.25 75:.25 {elise} 69:.5 r:.25 60:.25 64:.25 69:.25 \
                 71:.5 r:.25 64:.25 68:.25 71:.25 72:.5 r:.25 64:.25 76:.25 75:.25 \
                 {elise} 69:.5 r:.25 60:.25 64:.25 69:.25 \
                 71:.5 r:.25 64:.25 72:.25 71:.25 69:1"
            )),
            lower: voice(
                "r:.5 r:1.5 45:.25 52:.25 57:.25 r:.75 40:.25 52:.25 56:.25 r:.75 \
                 45:.25 52:.25 57:.25 r:.75 r:1.5 45:.25 52:.25 57:.25 r:.75 \
                 40:.25 52:.25 56:.25 r:.75 45:.25 52:.25 57:.5",
            ),
        },
        Piece {
            name: "greensleeves",
            style: Style::Melody,
            bpm: 84.0,
            bar: 3.0,
            pickup: 0.5,
            weight: six_eight,
            upper: voice(
                "69:.5 72:1 74:.5 76:.75 77:.25 76:.5 74:1 71:.5 67:.75 69:.25 71:.5 \
                 72:1 69:.5 69:.75 68:.25 69:.5 71:1 68:.5 64:1 \
                 69:.5 72:1 74:.5 76:.75 77:.25 76:.5 74:1 71:.5 67:.75 69:.25 71:.5 \
                 72:.75 71:.25 69:.5 68:.75 66:.25 68:.5 69:2.5",
            ),
            lower: Vec::new(),
        },
    ]
}

fn events(piece: &Piece) -> Res<Vec<Event>> {
    let time = |beats: f64| Micros::from_secs_f64(beats * 60.0 / piece.bpm);
    let mut events = Vec::new();
    for (voice, hand) in [(&piece.upper, Hand::Upper), (&piece.lower, Hand::Lower)] {
        let mut at = 0.0;
        for (keys, beats) in voice {
            let (start, end) = (time(at)?, time(at + beats)?);
            let place = (at - piece.pickup).rem_euclid(piece.bar);
            for key in keys {
                let note = TrackNote::new(Pitch::Key(*key), start, Micros(end.0 - start.0));
                events.push(Event::Note(note.hand(hand).weight((piece.weight)(place))));
            }
            at += beats;
        }
    }
    Ok(events)
}

fn main() -> Res<()> {
    let dir = std::env::args()
        .nth(1)
        .ok_or("usage: piano_expression DIR")?;
    let session = Session::new(RATE)?;
    let mut renderer = session.renderer();
    let mut kept: HashMap<_, Arc<[f32]>> = HashMap::new();
    for piece in pieces() {
        for (version, expression, pedal) in [
            ("plain", Expression::Plain, Pedal::None),
            ("expression", Expression::Improvised, Pedal::None),
            ("pedal", Expression::Improvised, Pedal::Improvised),
        ] {
            let piano = Instrument::Piano(Piano::default());
            let track = Track::new(piano, piece.style.clone(), events(&piece)?)
                .note_end(NoteEnd::Release)
                // Below the timeline's peak limit.
                .gain_db(-9.0)
                .expression(expression)
                .pedal(pedal);
            let plan = session.plan(&track)?;
            for clip in plan.clips() {
                let long_enough = |samples: &Arc<[f32]>| samples.len() >= clip.samples();
                if !kept.get(clip.id()).is_some_and(long_enough) {
                    let samples = renderer.render_clip(clip)?.samples;
                    kept.insert(clip.id().clone(), samples.into());
                }
            }
            let notes = plan.placements().iter().filter(|p| !p.release);
            let mut strengths: BTreeMap<&str, usize> = BTreeMap::new();
            for p in notes {
                let id = plan.clips()[p.clip].id().as_str();
                *strengths
                    .entry(id.split('-').nth(1).unwrap_or(""))
                    .or_default() += 1;
            }
            let held = plan.clips().iter().filter(|c| c.keep()).count();
            println!("{} {version}: {held} held clips, {strengths:?}", piece.name);
            let mut timeline = Timeline::new(RATE)?;
            timeline.add(Part::plan(plan, |clip| kept.get(clip.id()).cloned())?)?;
            let mut mixer = timeline.mixer();
            let mut out = vec![0.0f32; timeline.samples() as usize];
            mixer.fill(&mut out);
            write(&format!("{dir}/{}-{version}.wav", piece.name), &out)?;
        }
    }
    Ok(())
}

fn write(path: &str, samples: &[f32]) -> Res<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut wav = hound::WavWriter::create(path, spec)?;
    for &s in samples {
        wav.write_sample(s)?;
    }
    wav.finalize()?;
    Ok(())
}
