//! Renders melodies plain and with ornaments made up for them, over a left
//! hand and with an improvised expression, for listening.
//!
//! cargo run --release -p chiff --features arrange --example ornaments -- DIR
//!
//! Writes MELODY-INSTRUMENT-VERSION.wav (48 kHz, 32-bit float, mono) into
//! DIR: `plain`, `some` (an amount of 0.5) and `many` (1), and prints the
//! ornaments. The melodies are in the public domain: The Irish Washerwoman,
//! Greensleeves, and the Minuet in G by Christian Petzold.

use chiff::arrange::{
    Bars, Figure, Harmony, OrnamentStyle, left_hand, ornaments, track_chords, track_key,
};
use chiff::{
    Cello, Clarinet, Event, Flute, Harp, HarpKind, Harpsichord, Instrument, Micros, NoteEnd, Part,
    Pitch, Session, Style, Timeline, Track, TrackNote, improvise, play_ornaments,
};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

const RATE: u32 = 48_000;

struct Melody {
    name: &'static str,
    /// Eighths a minute, in a bar and before the first bar.
    speed: f64,
    bar: i64,
    upbeat: i64,
    /// Beats in a bar and what they are divided into.
    beats: u8,
    division: u8,
    /// Keys and lengths in eighths; a cello plays an octave lower.
    notes: String,
    instruments: Vec<(&'static str, Instrument)>,
}

fn melodies() -> Vec<Melody> {
    let folk = || Instrument::Harp(Harp::default().kind(HarpKind::Folk));
    let minuet = "74:2 67:1 69:1 71:1 72:1 74:2 67:2 67:2 76:2 72:1 74:1 76:1 78:1 79:2 67:2 67:2 \
                  72:2 74:1 72:1 71:1 69:1 71:2 72:1 71:1 69:1 67:1";
    vec![
        Melody {
            name: "irish-washerwoman",
            speed: 330.0,
            bar: 6,
            upbeat: 2,
            beats: 2,
            division: 3,
            notes: "74:1 72:1 71:1 67:1 67:1 62:1 67:1 67:1 71:1 67:1 71:1 74:1 72:1 71:1 \
                    72:1 69:1 69:1 64:1 69:1 69:1 72:1 69:1 72:1 76:1 74:1 72:1 \
                    71:1 67:1 67:1 62:1 67:1 67:1 71:1 67:1 71:1 74:1 72:1 71:1 \
                    72:1 71:1 72:1 69:1 74:1 72:1 71:1 67:1 67:1 67:3 \
                    79:1 74:1 79:1 79:1 74:1 79:1 79:1 74:1 79:1 83:1 81:1 79:1 \
                    78:1 74:1 78:1 78:1 74:1 78:1 78:1 74:1 78:1 81:1 79:1 78:1 \
                    76:1 79:1 79:1 74:1 79:1 79:1 72:1 79:1 79:1 71:1 79:1 79:1 \
                    72:1 71:1 72:1 69:1 74:1 72:1 71:1 67:1 67:1 67:3"
                .to_owned(),
            instruments: vec![
                ("folk-harp", folk()),
                ("flute", Instrument::Flute(Flute::default())),
                ("cello", Instrument::Cello(Cello::default())),
            ],
        },
        Melody {
            name: "greensleeves",
            speed: 200.0,
            bar: 6,
            upbeat: 1,
            beats: 2,
            division: 3,
            notes: "69:1 72:2 74:1 76:1.5 77:.5 76:1 74:2 71:1 67:1.5 69:.5 71:1 \
                    72:2 69:1 69:1.5 68:.5 69:1 71:2 68:1 64:2 \
                    69:1 72:2 74:1 76:1.5 77:.5 76:1 74:2 71:1 67:1.5 69:.5 71:1 \
                    72:1.5 71:.5 69:1 68:1.5 66:.5 68:1 69:6"
                .to_owned(),
            instruments: vec![
                ("folk-harp", folk()),
                ("flute", Instrument::Flute(Flute::default())),
                ("cello", Instrument::Cello(Cello::default())),
                ("clarinet", Instrument::Clarinet(Clarinet::default())),
            ],
        },
        Melody {
            name: "minuet",
            speed: 240.0,
            bar: 6,
            upbeat: 0,
            beats: 3,
            division: 2,
            notes: format!(
                "{minuet} 66:2 67:1 69:1 71:1 67:1 69:6 {minuet} 69:2 71:1 69:1 67:1 66:1 67:6"
            ),
            instruments: vec![(
                "harpsichord",
                Instrument::Harpsichord(Harpsichord::default()),
            )],
        },
    ]
}

fn main() -> Res<()> {
    let dir = std::env::args().nth(1).ok_or("usage: ornaments DIR")?;
    let session = Session::new(RATE)?;
    // Each version takes the sounds it has in common with the one before.
    let mut timeline = Timeline::new(RATE)?;
    for melody in melodies() {
        let time = |eighths: f64| Micros::from_secs_f64(eighths * 60.0 / melody.speed);
        let mut at = 0.0;
        let mut events = Vec::new();
        for note in melody.notes.split_whitespace() {
            let (key, length) = note.split_once(':').ok_or("key:length")?;
            let next = at + length.parse::<f64>()?;
            let (start, end) = (time(at)?, time(next)?);
            let length = Micros(end.0 - start.0);
            events.push(Event::Note(TrackNote::new(
                Pitch::Key(key.parse()?),
                start,
                length,
            )));
            at = next;
        }
        let mut starts = Vec::new();
        let mut bar = melody.upbeat;
        while (bar as f64) < at + melody.bar as f64 {
            starts.push(time(bar as f64)?);
            bar += melody.bar;
        }
        let bars = Bars::new(starts, melody.beats).division(melody.division);
        for (name, instrument) in &melody.instruments {
            let mut events = events.clone();
            if let Instrument::Cello(_) = instrument {
                for event in &mut events {
                    if let Event::Note(TrackNote {
                        pitch: Pitch::Key(key),
                        ..
                    }) = event
                    {
                        *key -= 12;
                    }
                }
            }
            let track = Track::new(instrument.clone(), Style::Melody, events)
                .seed(1)
                .note_end(NoteEnd::Release)
                // Below the timeline's peak limit.
                .gain_db(-9.0);
            let track = match instrument {
                Instrument::Flute(_) | Instrument::Clarinet(_) | Instrument::Cello(_) => track,
                _ => {
                    let key = track_key(&track, &bars)?.ok_or("a tune without notes")?;
                    let harmony = Harmony::new(key, track_chords(&track, &bars, key)?);
                    left_hand(track, &bars, Figure::usual(instrument), &harmony)?
                }
            };
            let style = OrnamentStyle::usual(instrument);
            // A tune for dancing on any instrument.
            let style = match melody.name {
                "irish-washerwoman" => OrnamentStyle::Folk,
                _ => style,
            };
            let expressed = improvise::expression(track.clone(), 0.5);
            for (version, amount) in [("plain", 0.0), ("some", 0.5), ("many", 1.0)] {
                let signs = ornaments(&track, &bars, style, amount, None);
                println!("{}-{name}-{version}: {signs:?}", melody.name);
                let track = play_ornaments(expressed.clone(), &signs, None);
                timeline = Timeline::sharing(&timeline);
                timeline.add(Part::track(&session, &track)?)?;
                while timeline.render_next(0)? {}
                let mut out = vec![0.0f32; timeline.samples() as usize];
                timeline.mixer().fill(&mut out);
                let spec = hound::WavSpec {
                    channels: 1,
                    sample_rate: RATE,
                    bits_per_sample: 32,
                    sample_format: hound::SampleFormat::Float,
                };
                let path = format!("{dir}/{}-{name}-{version}.wav", melody.name);
                let mut wav = hound::WavWriter::create(path, spec)?;
                for sample in out {
                    wav.write_sample(sample)?;
                }
                wav.finalize()?;
            }
        }
    }
    Ok(())
}
