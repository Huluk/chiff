//! Needs in crates/chiff-organ/Cargo.toml: [dev-dependencies] hound = "3.5.1"
//!
//! Renders a melody on the organ to a 48 kHz, 24-bit mono WAV, for listening.
//!
//! cargo run -p chiff-organ --example render_wav -- out.wav [preset] [swell=PERCENT] [midi:ms ...]
//!
//! preset: soft, light (default), bright, plenum, trumpet, oboe, flutes, full. swell: how far the swell box is open.
//! Notes are MIDI numbers with a length in ms, played legato; by default
//! C4 E4 G4 (60:900 64:900 67:1400). The output is the samples as
//! rendered, with 100 ms of silence on either side; the stops' data is
//! CC BY-SA 4.0, so a shared render credits `chiff_organ::CREDITS`.

use chiff::{
    Event, Instrument, Micros, Organ, Pitch, Registration, Session, Style, Swell, Track, TrackNote,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = args
        .next()
        .ok_or("usage: render_wav OUT.wav [preset] [swell=PERCENT] [midi:ms ...]")?;
    let mut rest: Vec<String> = args.collect();
    let registration = match rest.first().map(String::as_str) {
        Some(p) if !p.contains([':', '=']) => {
            let r = match p {
                "soft" => Registration::SOFT,
                "light" => Registration::LIGHT,
                "bright" => Registration::BRIGHT,
                "plenum" => Registration::PLENUM,
                "trumpet" => Registration::TRUMPET,
                "oboe" => Registration::OBOE,
                "flutes" => Registration::FLUTES,
                "full" => Registration::FULL,
                "krummhorn" => Registration::KRUMMHORN,
                _ => return Err(format!("unknown preset {p}").into()),
            };
            rest.remove(0);
            r
        }
        _ => Registration::LIGHT,
    };
    let mut swell = Swell::OPEN;
    if let Some(open) = rest.first().and_then(|r| r.strip_prefix("swell=")) {
        swell = Swell::percent(open.parse()?);
        rest.remove(0);
    }
    if rest.is_empty() {
        rest = ["60:900", "64:900", "67:1400"].map(String::from).to_vec();
    }
    let mut at = Micros(0);
    let events = rest
        .iter()
        .map(|n| {
            let (midi, ms) = n.split_once(':').ok_or(format!("{n}: want midi:ms"))?;
            let (start, length) = (at, Micros::from_millis(ms.parse()?));
            at.0 += length.0;
            let note = TrackNote::new(Pitch::Key(midi.parse()?), start, length).swell(swell);
            Ok(Event::Note(note))
        })
        .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;

    let session = Session::new(48_000)?.with_data(chiff_organ::data());
    let organ = Organ::default().registration(registration);
    let track = Track::new(Instrument::Organ(organ), Style::Melody, events);
    let sound = session.render(&track)?;

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: sound.sample_rate,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(&out, spec)?;
    let pad = sound.sample_rate as usize / 10;
    let full = 8_388_607.0; // 2^23 - 1
    for _ in 0..pad {
        wav.write_sample(0i32)?;
    }
    for s in &sound.samples {
        wav.write_sample((s.clamp(-1.0, 1.0) * full) as i32)?;
    }
    for _ in 0..pad {
        wav.write_sample(0i32)?;
    }
    wav.finalize()?;

    let peak = sound.samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    eprintln!(
        "{out}: {:.2} s, peak {:.1} dBFS",
        sound.samples.len() as f64 / f64::from(sound.sample_rate),
        20.0 * peak.log10()
    );
    Ok(())
}
