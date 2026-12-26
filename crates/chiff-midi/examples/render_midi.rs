//! Plays a MIDI file into a WAV: `cargo run --release -p chiff-midi --example
//! render_midi -- IN.mid OUT.wav [led] [stereo]`. With `led` the highest note of
//! each chord leads, for a score written out at one velocity; with `stereo` the
//! parts stand side by side, from half left to half right. The whole is brought
//! to −16 LUFS over its loudest 400 ms.

use std::error::Error;
use std::thread;

use chiff::{Lead, Part, Session, Stereo, Style, Timeline};

const RATE: u32 = 48_000;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output, how @ ..] = &args[..] else {
        return Err("want IN.mid OUT.wav [led] [stereo]".into());
    };
    if let Some(what) = how
        .iter()
        .find(|how| !["led", "stereo"].contains(&how.as_str()))
    {
        return Err(format!("{what} is neither led nor stereo").into());
    }
    let asked = |what: &str| how.iter().any(|how| how == what);
    let led = asked("led");
    let file = chiff_midi::read(&std::fs::read(input)?)?;
    let session = Session::new(RATE)?.with_data(chiff_organ::data());
    let mut tracks = Vec::new();
    for part in &file.parts {
        let Some(instrument) = part.instrument() else {
            eprintln!(
                "left out: {} notes of {:?}, program {}, percussion {:?}",
                part.notes.len(),
                part.name.as_deref().unwrap_or(""),
                part.program,
                part.percussion
            );
            continue;
        };
        let mut track = part.track(instrument);
        if led && matches!(track.style, Style::Harmony(_)) {
            track.style = Style::Harmony(Lead::Highest);
        }
        tracks.push(track);
    }
    let timeline = |gain_db: f64| -> Result<Timeline, chiff::Error> {
        let mut timeline = Timeline::new(RATE)?;
        if asked("stereo") {
            timeline = timeline.stereo(Stereo::default())?;
        }
        for (i, track) in tracks.iter().enumerate() {
            let pan = (i as f64 + 0.5) / tracks.len() as f64 - 0.5;
            timeline.add(Part::track(&session, track)?.gain_db(gain_db).pan(pan))?;
        }
        Ok(timeline)
    };
    let loudest = timeline(0.0)?.estimate();
    let timeline = timeline(if loudest.is_finite() {
        -16.0 - loudest
    } else {
        0.0
    })?;
    thread::scope(|scope| {
        let threads = thread::available_parallelism().map_or(1, usize::from);
        let render = || -> Result<(), chiff::Error> {
            while timeline.render_next(0)? {}
            Ok(())
        };
        let running: Vec<_> = (0..threads).map(|_| scope.spawn(render)).collect();
        running
            .into_iter()
            .try_for_each(|thread| thread.join().expect("no panic"))
    })?;
    let mut samples = vec![0.0; timeline.samples() as usize * timeline.channels()];
    timeline.mixer().fill(&mut samples);
    let spec = hound::WavSpec {
        channels: timeline.channels() as u16,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(output, spec)?;
    for sample in samples {
        wav.write_sample((sample * 32767.0).round() as i16)?;
    }
    wav.finalize()?;
    println!("{output}: {:?}", timeline.measure());
    Ok(())
}
