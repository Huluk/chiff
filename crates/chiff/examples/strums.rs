//! Renders a guitar's strums in each of its styles, for listening.
//!
//! cargo run --release -p chiff --features arrange --example strums -- DIR
//!
//! Writes 48 kHz, 16-bit, mono WAV files into DIR: `styles.wav`, the same chords in each
//! style, one after another; `ode-STYLE.wav`, Beethoven's Ode to Joy on a flute over
//! them; `lullaby-STYLE.wav`, Brahms's lullaby, in 3/4; `jig.wav` and `greensleeves.wav`,
//! The Irish Washerwoman as a jig and Greensleeves as folk, in 6/8; `paloma.wav` and
//! `paloma-folk.wav`, Yradier's La Paloma as a habanera and as folk, in 2/4. The tunes are in
//! the public domain. Prints the strokes of the first two bars.

use chiff::arrange::{Chord, ChordKind, Metre, StrumStyle, Strumming, Tune, TuneNote, strums};
use chiff::{
    Event, Flute, Guitar, GuitarAttack, GuitarKind, Instrument, Micros, PalmMute, Part, Pitch,
    Session, Style, Timeline, Track, TrackNote, Variation, improvise,
};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

const RATE: u32 = 48_000;
/// Ticks of a quarter note.
const Q: i64 = 480;

/// Each with a tempo that suits it, and whether its guitar has nylon strings.
const STYLES: [(&str, StrumStyle, f64, bool); 6] = [
    ("folk", StrumStyle::Folk, 108.0, false),
    ("calm", StrumStyle::Calm, 84.0, false),
    ("bass-and-strum", StrumStyle::BassAndStrum, 116.0, false),
    ("rock", StrumStyle::Rock, 126.0, false),
    ("bossa-nova", StrumStyle::BossaNova, 126.0, true),
    ("habanera", StrumStyle::Habanera, 120.0, true),
];

const ODE: &str = "64:1 64:1 65:1 67:1 67:1 65:1 64:1 62:1 60:1 60:1 62:1 64:1 64:1.5 62:.5 62:2 \
                   64:1 64:1 65:1 67:1 67:1 65:1 64:1 62:1 60:1 60:1 62:1 64:1 62:1.5 60:.5 60:2";
const LULLABY: &str = "69:.5 69:.5 72:1.5 69:.5 69:1 72:2 69:.5 72:.5 77:1 76:1.5 74:.5 \
                       74:1 72:1 67:.5 69:.5 70:1 67:1 67:.5 69:.5 70:2 \
                       67:.5 70:.5 76:.5 74:.5 72:1 76:1 77:3";
const JIG: &str = "74:.5 72:.5 71:.5 67:.5 67:.5 62:.5 67:.5 67:.5 71:.5 67:.5 71:.5 74:.5 72:.5 71:.5 \
                   72:.5 69:.5 69:.5 64:.5 69:.5 69:.5 72:.5 69:.5 72:.5 76:.5 74:.5 72:.5 \
                   71:.5 67:.5 67:.5 62:.5 67:.5 67:.5 71:.5 67:.5 71:.5 74:.5 72:.5 71:.5 \
                   72:.5 71:.5 72:.5 69:.5 74:.5 72:.5 71:.5 67:.5 67:.5 67:1";
const GREENSLEEVES: &str = "69:.5 72:1 74:.5 76:.75 77:.25 76:.5 74:1 71:.5 67:.75 69:.25 71:.5 \
                            72:1 69:.5 69:.75 68:.25 69:.5 71:1 68:.5 64:1 69:.5 \
                            72:1 74:.5 76:.75 77:.25 76:.5 74:1 71:.5 67:.75 69:.25 71:.5 \
                            72:.75 71:.25 69:.5 68:.75 66:.25 68:.5 69:3";

/// The first lines of the verse and of the refrain, after the print of Oliver Ditson,
/// Boston, about 1885. `r` is a rest.
const PALOMA: &str = "67:.5 67:7/3 64:1/3 65:1/3 67:.5 69:.5 71:1/3 72:1/3 69:1/3 71:.5 67:.5 65:2 \
                      r:1.5 74:.5 74:7/3 76:1/3 72:1/3 74:.5 71:.5 72:1/3 71:1/3 69:1/3 67:.5 65:.5 \
                      64:3 r:1 \
                      72:1/3 72:1/3 72:1/3 72:.5 71:.5 74:1/3 74:1/3 72:1/3 71:.5 69:.5 69:.5 67:3.5 \
                      71:1/3 71:1/3 71:1/3 71:.5 69:.5 69:1/3 67:1/3 67:1/3 67:.5 69:.5 \
                      67:.25 65:.25 64:3.5";

fn tune(notes: &str) -> Res<Tune> {
    let mut at = 0;
    let mut read = Vec::new();
    for note in notes.split_whitespace() {
        let (key, length) = note.split_once(':').ok_or("key:length")?;
        let (length, parts) = length.split_once('/').unwrap_or((length, "1"));
        let length = (length.parse::<f64>()? * Q as f64) as i64 / parts.parse::<i64>()?;
        if key != "r" {
            read.push(TuneNote::new(key.parse()?, at, length));
        }
        at += length;
    }
    Ok(Tune::new(read, Q))
}

/// The guitar's track, and the tune's on a flute an octave higher.
fn tracks(
    name: &str,
    tune: &Tune,
    chords: &[(i64, Chord)],
    (style, bpm, nylon): (StrumStyle, f64, bool),
) -> Res<(Track, Track)> {
    let time = |ticks: i64| Micros((ticks as f64 * 60e6 / (bpm * Q as f64)).round() as i64);
    let strums = strums(tune, chords, &Strumming::default().style(style))?;
    print!("{name}:");
    for strum in strums.iter().filter(|s| s.start < 8 * Q) {
        let muted = if strum.palm_mute == PalmMute::OFF {
            ""
        } else {
            "x"
        };
        print!(" {}:{:?}{muted}", strum.start as f64 / Q as f64, strum.keys);
    }
    println!();
    let events = strums
        .iter()
        .map(|strum| Event::Chord(strum.track_chord(time(strum.start), time(strum.length))));
    let guitar = if nylon {
        let finger = Guitar::default().attack(GuitarAttack::Finger);
        finger.kind(GuitarKind::Classical)
    } else {
        Guitar::default()
    };
    let guitar = Track::new(Instrument::Guitar(guitar), Style::Strums, events.collect())
        .variation(Variation::PerSound)
        .seed(1)
        .gain_db(-9.0);
    let sung = tune.notes.iter().map(|note| {
        let pitch = Pitch::Key(note.key + 12);
        let (start, end) = (time(note.start), time(note.start + note.length));
        Event::Note(TrackNote::new(pitch, start, Micros(end.0 - start.0)))
    });
    let flute = Instrument::Flute(Flute::default());
    let flute = Track::new(flute, Style::Melody, sung.collect()).gain_db(-22.0);
    Ok((guitar, improvise::expression(flute, 0.5)))
}

fn render(tracks: &[&Track]) -> Res<Vec<f32>> {
    let session = Session::new(RATE)?;
    let mut timeline = Timeline::new(RATE)?;
    for track in tracks {
        timeline.add(Part::track(&session, track)?)?;
    }
    while timeline.render_next(0)? {}
    let mut out = vec![0.0f32; timeline.samples() as usize];
    timeline.mixer().fill(&mut out);
    Ok(out)
}

fn write(path: String, samples: &[f32]) -> Res<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(path, spec)?;
    for sample in samples {
        wav.write_sample((sample.clamp(-1.0, 1.0) * 32767.0).round() as i16)?;
    }
    Ok(wav.finalize()?)
}

fn main() -> Res<()> {
    let dir = std::env::args().nth(1).ok_or("usage: strums DIR")?;
    let major = |root| Chord::new(root, ChordKind::Major);
    let (c, g, f) = (major(0), major(7), major(5));
    let minor = Chord::new(9, ChordKind::Minor);
    let g7 = Chord::new(7, ChordKind::Seventh);

    let held = tune(&"72:4 ".repeat(5))?;
    let bars = [c, minor, f, g, c];
    let bars: Vec<_> = (0..).step_by(4 * Q as usize).zip(bars).collect();
    let ode = tune(ODE)?;
    let below = [
        (0, c),
        (4, g),
        (8, c),
        (12, g),
        (16, c),
        (20, g),
        (24, c),
        (28, g),
        (30, c),
    ];
    let below = below.map(|(quarter, chord)| (quarter * Q, chord));
    let mut all = Vec::new();
    for (name, style, bpm, nylon) in STYLES {
        let how = (style, bpm, nylon);
        all.extend(render(&[&tracks(name, &held, &bars, how)?.0])?);
        all.extend(vec![0.0; RATE as usize / 2]);
        let (guitar, flute) = tracks(name, &ode, &below, how)?;
        write(
            format!("{dir}/ode-{name}.wav"),
            &render(&[&guitar, &flute])?,
        )?;
    }
    write(format!("{dir}/styles.wav"), &all)?;

    let lullaby = tune(LULLABY)?.metre(Metre::new(3, 4)).downbeat(Q);
    let c7 = Chord::new(0, ChordKind::Seventh);
    let below = [(1, f), (13, c7), (25, f)].map(|(quarter, chord)| (quarter * Q, chord));
    for (name, style, _, nylon) in STYLES {
        let (guitar, flute) = tracks(name, &lullaby, &below, (style, 92.0, nylon))?;
        write(
            format!("{dir}/lullaby-{name}.wav"),
            &render(&[&guitar, &flute])?,
        )?;
    }

    let (d, e) = (major(2), major(4));
    let two = Chord::new(9, ChordKind::Minor);
    // Each chord with the eighth it starts on, after the upbeat.
    let jig = [(0, g), (12, two), (24, g), (36, c), (39, d), (42, g)];
    let slow = [
        (0, two),
        (6, g),
        (12, two),
        (18, e),
        (24, two),
        (30, g),
        (36, two),
        (39, e),
    ];
    let slow = slow.into_iter().chain([(42, two)]).collect();
    for (name, style, notes, upbeat, bpm, below) in [
        ("jig", StrumStyle::Jig, JIG, 2, 165.0, jig.to_vec()),
        (
            "greensleeves",
            StrumStyle::Folk,
            GREENSLEEVES,
            1,
            84.0,
            slow,
        ),
    ] {
        let upbeat = upbeat * Q / 2;
        let song = tune(notes)?.metre(Metre::new(6, 8)).downbeat(upbeat);
        let below = below.into_iter();
        let below: Vec<_> = below
            .map(|(at, chord)| (upbeat + at * Q / 2, chord))
            .collect();
        let how = (style, bpm, false);
        let (guitar, flute) = tracks(name, &song, &below, how)?;
        write(format!("{dir}/{name}.wav"), &render(&[&guitar, &flute])?)?;
    }

    let paloma = tune(PALOMA)?.metre(Metre::new(2, 4)).downbeat(Q / 2);
    // Each chord with the bar it starts on.
    let below = [(0, c), (3, g7), (8, c), (12, g7), (16, c)];
    let below = below.map(|(bar, chord)| (Q / 2 + bar * 2 * Q, chord));
    for (name, style) in [
        ("paloma", StrumStyle::Habanera),
        ("paloma-folk", StrumStyle::Folk),
    ] {
        let (guitar, flute) = tracks(name, &paloma, &below, (style, 66.0, true))?;
        write(format!("{dir}/{name}.wav"), &render(&[&guitar, &flute])?)?;
    }
    Ok(())
}
