//! Renders melodies alone, and with a left hand made up under them in each
//! figure, on the piano, the organ, both harps and the harpsichord, and on two
//! guitars fingerstyle, all with an improvised expression, for listening.
//!
//! cargo run --release -p chiff-organ --example left_hand -- DIR
//!
//! Writes MELODY-INSTRUMENT-VERSION.wav (48 kHz, 32-bit float, mono) into DIR. The
//! melodies are in the public domain: Beethoven's Ode to Joy, Greensleeves
//! and Brahms's lullaby, written here without any chord.

use chiff::arrange::{Bars, Figure, Harmony, fingerstyle, left_hand, track_chords, track_key};
use chiff::{
    Event, Guitar, GuitarKind, Harp, HarpKind, Harpsichord, Instrument, Micros, NoteEnd, Organ,
    Part, Piano, Pitch, Session, Style, Timeline, Track, TrackNote, improvise,
};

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
        },
    ]
}

fn instruments() -> [(&'static str, Instrument); 7] {
    [
        ("piano", Instrument::Piano(Piano::default())),
        ("organ", Instrument::Organ(Organ::default())),
        ("harp", Instrument::Harp(Harp::default())),
        (
            "folk-harp",
            Instrument::Harp(Harp::default().kind(HarpKind::Folk)),
        ),
        (
            "harpsichord",
            Instrument::Harpsichord(Harpsichord::default()),
        ),
        (
            "nylon-guitar",
            Instrument::Guitar(Guitar::default().kind(GuitarKind::Classical)),
        ),
        ("steel-guitar", Instrument::Guitar(Guitar::default())),
    ]
}

fn main() -> Res<()> {
    let dir = std::env::args().nth(1).ok_or("usage: left_hand DIR")?;
    let session = Session::new(RATE)?.with_data(chiff_organ::data());
    // Each version takes the sounds it has in common with the one before.
    let mut timeline = Timeline::new(RATE)?;
    for melody in melodies() {
        let time = |quarters: f64| Micros::from_secs_f64(quarters * 60.0 / melody.bpm);
        let mut at = 0.0;
        let mut events = Vec::new();
        for note in melody.notes.split_whitespace() {
            let (key, length) = note.split_once(':').ok_or("key:length")?;
            let next = at + length.parse::<f64>()?;
            if key != "r" {
                let (start, end) = (time(at)?, time(next)?);
                let pitch = Pitch::Key(key.parse()?);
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
        for ((name, instrument), (version, figure)) in [
            ("alone", None),
            ("broken", Some(Figure::Broken)),
            ("bass-and-chords", Some(Figure::BassAndChords)),
            ("held", Some(Figure::Held)),
            ("hymn", Some(Figure::Hymn)),
            ("moving-bass", Some(Figure::MovingBass)),
            ("open-fifths", Some(Figure::OpenFifths)),
            ("open-chords", Some(Figure::OpenChords)),
            ("rising", Some(Figure::Rising)),
            ("strong-and-weak", Some(Figure::StrongAndWeak)),
        ]
        .into_iter()
        .flat_map(|version| instruments().map(|on| (on, version)))
        {
            // A guitar has its own accompaniment in place of the figures.
            let on_guitar = matches!(instrument, Instrument::Guitar(_));
            let version = match figure {
                Some(Figure::Broken) if on_guitar => "fingerstyle",
                Some(_) if on_guitar => continue,
                _ => version,
            };
            let track = Track::new(instrument, Style::Melody, events.clone())
                .note_end(NoteEnd::Release)
                // Below the timeline's peak limit.
                .gain_db(-9.0);
            let track = match figure {
                Some(figure) => {
                    let key = track_key(&track, &bars)?.ok_or("a tune without notes")?;
                    let harmony = Harmony::new(key, track_chords(&track, &bars, key)?);
                    if on_guitar {
                        fingerstyle(track, &bars, &harmony)?
                    } else {
                        left_hand(track, &bars, figure, &harmony)?
                    }
                }
                None => track,
            };
            let track = improvise::expression(track, 0.5);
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
    Ok(())
}
