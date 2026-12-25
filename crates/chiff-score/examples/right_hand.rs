//! Renders melodies on the piano over a left hand, the right hand playing the
//! tune alone and with notes made up under it, with an improvised expression
//! and rubato, for listening.
//!
//! cargo run --release -p chiff-score --example right_hand -- DIR
//!
//! Writes MELODY-VERSION.wav (48 kHz, 32-bit float, mono) into DIR: `tune`,
//! `fuller` (an amount of 0.5) and `fullest` (0.9), and prints the notes. The
//! melodies are in the public domain: Beethoven's Ode to Joy, in G,
//! Greensleeves and Brahms's lullaby, written here without any chord.

use std::collections::HashMap;
use std::sync::Arc;

use chiff::{
    Event, Instrument, Micros, NoteEnd, Part, Piano, Pitch, Session, Style, Timeline, Track,
    TrackNote, improvise,
};
use chiff_score::{Bars, Figure, Harmony, left_hand, right_hand};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

const RATE: u32 = 48_000;

struct Melody {
    name: &'static str,
    /// Quarter notes a minute, in a bar and before the first bar.
    bpm: f64,
    bar: f64,
    upbeat: f64,
    /// Beats in a bar and what they are divided into.
    beats: u8,
    division: u8,
    /// Keys (r: a rest) and lengths in quarter notes.
    notes: String,
    figure: Figure,
    /// Semitones the tune is played higher.
    up: u8,
}

fn melodies() -> Vec<Melody> {
    let ode = "64:1 64:1 65:1 67:1 67:1 65:1 64:1 62:1 60:1 60:1 62:1 64:1";
    vec![
        Melody {
            name: "ode-to-joy",
            bpm: 126.0,
            bar: 4.0,
            upbeat: 0.0,
            beats: 4,
            division: 2,
            notes: format!(
                "{ode} 64:1.5 62:.5 62:2 {ode} 62:1.5 60:.5 60:2 \
                 62:1 62:1 64:1 60:1 62:1 64:.5 65:.5 64:1 60:1 \
                 62:1 64:.5 65:.5 64:1 62:1 60:1 62:1 55:2 \
                 {ode} 62:1.5 60:.5 60:2"
            ),
            figure: Figure::BassAndChords,
            up: 7,
        },
        Melody {
            name: "greensleeves",
            bpm: 100.0,
            bar: 3.0,
            upbeat: 0.5,
            beats: 2,
            division: 3,
            notes: "69:.5 72:1 74:.5 76:.75 77:.25 76:.5 74:1 71:.5 67:.75 69:.25 71:.5 \
                    72:1 69:.5 69:.75 68:.25 69:.5 71:1 68:.5 64:1 \
                    69:.5 72:1 74:.5 76:.75 77:.25 76:.5 74:1 71:.5 67:.75 69:.25 71:.5 \
                    72:.75 71:.25 69:.5 68:.75 66:.25 68:.5 69:3"
                .to_owned(),
            figure: Figure::Broken,
            up: 0,
        },
        Melody {
            name: "lullaby",
            bpm: 84.0,
            bar: 3.0,
            upbeat: 1.0,
            beats: 3,
            division: 2,
            notes: "69:.5 69:.5 72:1.5 69:.5 69:1 72:2 69:.5 72:.5 77:1 76:1.5 74:.5 \
                    74:1 72:1 67:.5 69:.5 70:1 67:1 67:.5 69:.5 70:2 \
                    67:.5 70:.5 76:.5 74:.5 72:1 76:1 77:3"
                .to_owned(),
            figure: Figure::Broken,
            up: 0,
        },
    ]
}

fn main() -> Res<()> {
    let dir = std::env::args().nth(1).ok_or("usage: right_hand DIR")?;
    let session = Session::new(RATE)?;
    let given = Harmony::default();
    let mut renderer = session.renderer();
    let mut kept: HashMap<_, Arc<[f32]>> = HashMap::new();
    for melody in melodies() {
        let time = |quarters: f64| Micros::from_secs_f64(quarters * 60.0 / melody.bpm);
        let mut at = 0.0;
        let mut events = Vec::new();
        for note in melody.notes.split_whitespace() {
            let (key, length) = note.split_once(':').ok_or("key:length")?;
            let next = at + length.parse::<f64>()?;
            if key != "r" {
                let (start, end) = (time(at)?, time(next)?);
                let pitch = Pitch::Key(key.parse::<u8>()? + melody.up);
                let length = Micros(end.0 - start.0);
                events.push(Event::Note(TrackNote::new(pitch, start, length)));
            }
            at = next;
        }
        let mut starts = Vec::new();
        let mut bar = melody.upbeat;
        while bar < at + melody.bar {
            starts.push(time(bar)?);
            bar += melody.bar;
        }
        let bars = Bars::new(starts, melody.beats).division(melody.division);
        for (version, amount) in [("tune", 0.0), ("fuller", 0.5), ("fullest", 0.9)] {
            let instrument = Instrument::Piano(Piano::default());
            let track = Track::new(instrument, Style::Melody, events.clone())
                .note_end(NoteEnd::Release)
                // Below the timeline's peak limit.
                .gain_db(-9.0);
            let track = right_hand(track, &bars, amount, &given);
            print(&format!("{}-{version}", melody.name), &track, events.len());
            let track = left_hand(track, &bars, melody.figure, &given);
            let rubato = improvise::rubato(&track, 0.4);
            let track = rubato.apply(improvise::expression(track, 0.5));
            let plan = session.plan(&track)?;
            for clip in plan.clips() {
                let long_enough = |samples: &Arc<[f32]>| samples.len() >= clip.samples();
                if !kept.get(clip.id()).is_some_and(long_enough) {
                    let samples = renderer.render_clip(clip)?.samples;
                    kept.insert(clip.id().clone(), samples.into());
                }
            }
            let mut timeline = Timeline::new(RATE)?;
            timeline.add(Part::plan(plan, |clip| kept.get(clip.id()).cloned())?)?;
            let mut out = vec![0.0f32; timeline.samples() as usize];
            timeline.mixer().fill(&mut out);
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let path = format!("{dir}/{}-{version}.wav", melody.name);
            let mut wav = hound::WavWriter::create(path, spec)?;
            for sample in out {
                wav.write_sample(sample)?;
            }
            wav.finalize()?;
        }
    }
    Ok(())
}

/// Prints each note of the tune with those under it.
fn print(name: &str, track: &Track, tune: usize) {
    let key = |event: &Event| match event {
        Event::Note(note) => match note.pitch {
            Pitch::Key(key) => (note.start, key),
            _ => (note.start, 0),
        },
        _ => (Micros(0), 0),
    };
    let (tune, added) = track.events.split_at(tune);
    print!("{name}:");
    for (start, sung) in tune.iter().map(key) {
        print!(" {sung}");
        for (_, under) in added.iter().map(key).filter(|added| added.0 == start) {
            print!("/{under}");
        }
    }
    println!();
}
