//! Renders melodies on the organ over a hymn's left hand, the right hand playing the
//! tune alone and in each of its figures, for listening.
//!
//! cargo run --release -p chiff-organ --example right_hand -- DIR
//!
//! Writes MELODY-VERSION.wav (48 kHz, 32-bit float, mono) into DIR and prints the
//! notes. The right hand plays the Principal and the Octave, the left the Gedackt,
//! but the right hand's stops under a moving voice.
//! The melodies are in the public domain: Großer Gott, wir loben
//! dich (Vienna, about 1774), the second half of Schulz's Der Mond ist aufgegangen and
//! of Beethoven's Ode to Joy, and Greensleeves, written here without any chord.

use chiff::arrange::{
    Bars, Figure, Harmony, RightFigure, left_hand, right_hand, track_chords, track_key,
};
use chiff::{
    Event, Hand, Instrument, Micros, NoteEnd, Organ, Part, Pitch, Registration, Session, Style,
    Timeline, Track, TrackNote,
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
    /// Keys and lengths in quarter notes.
    notes: String,
}

fn melodies() -> Vec<Melody> {
    vec![
        Melody {
            name: "grosser-gott",
            bpm: 72.0,
            bar: 3.0,
            upbeat: 0.0,
            beats: 3,
            division: 2,
            notes: "69:2 71:1 72:1 71:1 69:1 71:2 72:1 74:3 \
                    76:2 76:1 74:1 72:1 71:1 72:1 71:1 69:1 67:3"
                .to_owned(),
        },
        Melody {
            name: "der-mond-ist-aufgegangen",
            bpm: 66.0,
            bar: 4.0,
            upbeat: 1.0,
            beats: 4,
            division: 2,
            notes: "65:1 67:1 65:1 70:1 69:1 67:2 65:1 69:1 69:1 69:1 74:1 72:1 70:2 69:1 \
                    69:1 69:1 69:1 70:1 69:1 67:2 65:3"
                .to_owned(),
        },
        Melody {
            name: "ode-to-joy",
            bpm: 112.0,
            bar: 4.0,
            upbeat: 0.0,
            beats: 4,
            division: 2,
            notes: "69:1 69:1 71:1 67:1 69:1 71:.5 72:.5 71:1 67:1 \
                    69:1 71:.5 72:.5 71:1 69:1 67:1 69:1 62:2 \
                    71:1 71:1 72:1 74:1 74:1 72:1 71:1 69:1 67:1 67:1 69:1 71:1 \
                    69:1.5 67:.5 67:2"
                .to_owned(),
        },
        Melody {
            name: "greensleeves",
            bpm: 92.0,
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
    ]
}

fn main() -> Res<()> {
    let dir = std::env::args().nth(1).ok_or("usage: right_hand DIR")?;
    let session = Session::new(RATE)?.with_data(chiff_organ::data());
    let mut timeline = Timeline::new(RATE)?;
    for melody in melodies() {
        let time = |quarters: f64| Micros::from_secs_f64(quarters * 60.0 / melody.bpm);
        let mut at = 0.0;
        let mut events = Vec::new();
        for note in melody.notes.split_whitespace() {
            let (key, length) = note.split_once(':').ok_or("key:length")?;
            let next = at + length.parse::<f64>()?;
            let (start, end) = (time(at)?, time(next)?);
            let length = Micros(end.0 - start.0);
            let pitch = Pitch::Key(key.parse()?);
            events.push(Event::Note(TrackNote::new(pitch, start, length)));
            at = next;
        }
        let mut starts = Vec::new();
        let mut bar = melody.upbeat;
        while bar < at + melody.bar {
            starts.push(time(bar)?);
            bar += melody.bar;
        }
        let bars = Bars::new(starts, melody.beats).division(melody.division);
        for (version, figure) in [
            ("tune", None),
            ("second-voice", Some(RightFigure::SecondVoice)),
            ("moving-voice", Some(RightFigure::MovingVoice)),
            ("suspensions", Some(RightFigure::Suspensions)),
        ] {
            let on = |stops| Instrument::Organ(Organ::default().registration(stops));
            let track = Track::new(on(Registration::LIGHT), Style::Melody, events.clone())
                .note_end(NoteEnd::Release)
                // Below the timeline's peak limit.
                .gain_db(-9.0);
            let key = track_key(&track, &bars)?.ok_or("a tune without notes")?;
            let harmony = Harmony::new(key, track_chords(&track, &bars, key)?);
            let track = match figure {
                Some(figure) => right_hand(track, &bars, figure, &harmony)?,
                None => track,
            };
            let both = left_hand(track.clone(), &bars, Figure::Hymn, &harmony)?;
            print(&format!("{}-{version}", melody.name), &both, melody.bpm);
            // The left hand on a manual of its own.
            let mut lower = both.clone();
            // Under a moving voice all sing alike.
            if figure != Some(RightFigure::MovingVoice) {
                lower.instrument = on(Registration::SOFT);
            }
            lower
                .events
                .retain(|event| matches!(event, Event::Note(n) if n.hand == Hand::Lower));
            timeline = Timeline::sharing(&timeline);
            timeline.add(Part::track(&session, &track)?)?;
            timeline.add(Part::track(&session, &lower)?)?;
            while timeline.render_next(0)? {}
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

/// Prints each note of `track`: its hand, its start and length in quarter notes, its
/// key and its gain.
fn print(name: &str, track: &Track, bpm: f64) {
    println!("# {name}");
    for event in &track.events {
        if let Event::Note(note) = event
            && let Pitch::Key(key) = note.pitch
        {
            let quarters = |time: Micros| time.0 as f64 * bpm / 60e6;
            let (start, length) = (quarters(note.start), quarters(note.length));
            println!(
                "{:?} {start:.2} {length:.2} {key} {:.1}",
                note.hand, note.gain_db
            );
        }
    }
}
