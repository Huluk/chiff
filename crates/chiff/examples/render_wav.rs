//! Renders notes on one instrument to a 48 kHz, 24-bit mono WAV, for
//! listening.
//!
//! cargo run -p chiff --example render_wav -- OUT.wav INSTRUMENT [NOTE ...]
//!
//! INSTRUMENT: plain, piano, piano_pedal, upright, harp, harpsichord (or one
//! registration of it: harpsichord_back, _front, _double, _four, _lute),
//! guitar, arch_top, classical, flute, clarinet, cello, pizzicato, bass_clarinet, b_flat_clarinet, male, female (voices),
//! claves, metronome. The organ needs its data package: see
//! chiff-organ's render_wav example.
//!
//! NOTE is `midi:ms`, a chord `midi+midi+...:ms`; on the claves and the
//! metronome `hit:ms`, a hit and the time to the next. By default C4 E4
//! G4 (60:900 64:900 67:1400), or four hits of 500 ms. Notes
//! alone are played as one melody, legato; with a chord among them each
//! note or chord is rendered on its own and they follow one another, as long
//! as given; a chord on an instrument that plays none is its notes struck
//! together, each at 1/√n. 100 ms of silence on either side.

use chiff::{
    Capability, Cello, CelloTechnique, Chord, Clarinet, ClarinetKind, ClarinetSound, Claves, Event,
    Flute, Guitar, GuitarKind, Harp, HarpKind, Harpsichord, HarpsichordRegistration,
    HarpsichordStop, Hit, Instrument, Metronome, Micros, Note, Piano, PianoKind, PianoPedal, Pitch,
    PlainTone, Renderer, Session, Singer, Sound, Style, Track, TrackNote, Voice,
};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

const RATE: u32 = 48_000;

fn pedal(name: &str) -> PianoPedal {
    match name {
        "piano_pedal" => PianoPedal::DOWN,
        _ => PianoPedal::UP,
    }
}

fn instrument(name: &str) -> Res<Instrument> {
    let only = |kind| Instrument::Clarinet(Clarinet::default().sound(ClarinetSound::Only(kind)));
    let drawn = |stops: &[HarpsichordStop]| {
        let registration = HarpsichordRegistration::new(stops);
        Instrument::Harpsichord(Harpsichord::default().registration(registration))
    };
    Ok(match name {
        "plain" => Instrument::PlainTone(PlainTone::default()),
        "piano" | "piano_pedal" => Instrument::Piano(Piano::default()),
        "upright" => Instrument::Piano(Piano::default().kind(PianoKind::Upright)),
        "harp" => Instrument::Harp(Harp::default()),
        "folk_harp" => Instrument::Harp(Harp::default().kind(HarpKind::Folk)),
        "harpsichord" => Instrument::Harpsichord(Harpsichord::default()),
        "harpsichord_back" => drawn(&[HarpsichordStop::Back8]),
        "harpsichord_front" => drawn(&[HarpsichordStop::Front8]),
        "harpsichord_double" => drawn(&[HarpsichordStop::Back8, HarpsichordStop::Front8]),
        "harpsichord_four" => drawn(&[HarpsichordStop::Choir4]),
        "harpsichord_lute" => drawn(&[HarpsichordStop::Lute8]),
        "guitar" => Instrument::Guitar(Guitar::default()),
        "arch_top" => Instrument::Guitar(Guitar::default().kind(GuitarKind::ArchTop)),
        "classical" => Instrument::Guitar(Guitar::default().kind(GuitarKind::Classical)),
        "flute" => Instrument::Flute(Flute::default()),
        "clarinet" => Instrument::Clarinet(Clarinet::default()),
        "cello" => Instrument::Cello(Cello::default()),
        "pizzicato" => Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato)),
        "bass_clarinet" => only(ClarinetKind::Bass),
        "b_flat_clarinet" => only(ClarinetKind::BFlat),
        "male" => Instrument::Voice(Voice::new(Singer::male())),
        "female" => Instrument::Voice(Voice::new(Singer::female())),
        "claves" => Instrument::Claves(Claves::default()),
        "metronome" => Instrument::Metronome(Metronome::default()),
        _ => return Err(format!("unknown instrument {name}").into()),
    })
}

fn hz(midi: &str) -> Res<f64> {
    let midi: f64 = midi.parse()?;
    Ok(440.0 * 2f64.powf((midi - 69.0) / 12.0))
}

/// Each note's pitches and length.
fn notes(args: &[String]) -> Res<Vec<(Vec<f64>, Micros)>> {
    args.iter()
        .map(|n| {
            let (pitches, ms) = n.split_once(':').ok_or(format!("{n}: want midi:ms"))?;
            let length = Micros::from_millis(ms.parse()?);
            if pitches == "hit" {
                return Ok((Vec::new(), length));
            }
            let pitches = pitches.split('+').map(hz).collect::<Res<Vec<_>>>()?;
            Ok((pitches, length))
        })
        .collect()
}

/// `hz`, off equal temperament or on it.
fn pitch(hz: f64) -> Pitch {
    let key = 69.0 + 12.0 * (hz / 440.0).log2();
    let nearest = key.round().clamp(0.0, 127.0);
    Pitch::Exact {
        key: nearest as u8,
        cents: (key - nearest) * 100.0,
    }
}

fn samples_of(length: Micros) -> usize {
    usize::try_from(length.0.max(0) * i64::from(RATE) / 1_000_000).unwrap_or(0)
}

fn main() -> Res<()> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: render_wav OUT.wav INSTRUMENT [midi:ms | midi+midi:ms | hit:ms ...]";
    let out = args.next().ok_or(usage)?;
    let name = args.next().ok_or(usage)?;
    let (instrument, pedal) = (instrument(&name)?, pedal(&name));
    let mut rest: Vec<String> = args.collect();
    if rest.is_empty() {
        rest = if instrument.supports(Capability::Hit) {
            vec!["hit:500".to_string(); 4]
        } else {
            ["60:900", "64:900", "67:1400"].map(String::from).to_vec()
        };
    }
    let notes = notes(&rest)?;
    let mut renderer = Renderer::new(RATE)?;
    let single = notes.iter().all(|(p, _)| p.len() == 1);
    let samples = if single && notes.len() > 1 && instrument.supports(Capability::Melody) {
        let mut at = Micros(0);
        let note = |(hz, length): &(Vec<f64>, Micros)| {
            let start = at;
            at.0 += length.0;
            Event::Note(TrackNote::new(pitch(hz[0]), start, *length))
        };
        let events = notes.iter().map(note).collect();
        let track = Track::new(instrument, Style::Melody, events).pedal(vec![(Micros(0), pedal)]);
        Session::new(RATE)?.render(&track)?.samples
    } else {
        let mut mix: Vec<f32> = Vec::new();
        let mut at = 0;
        for (pitches, length) in notes {
            let sounds = match pitches.len() {
                0 => vec![Sound::Hit(Hit::new(instrument.clone()))],
                n if n > 1 && instrument.supports(Capability::Chord) => {
                    let chord = Chord::new(instrument.clone(), pitches, length);
                    vec![Sound::Chord(chord.pedal(pedal))]
                }
                _ => pitches
                    .iter()
                    .map(|hz| Sound::Note(Note::new(instrument.clone(), *hz, length).pedal(pedal)))
                    .collect(),
            };
            let gain = 1.0 / (sounds.len() as f32).sqrt();
            for sound in sounds {
                let rendered = renderer.render(&sound)?.samples;
                mix.resize(mix.len().max(at + rendered.len()), 0.0);
                for (to, s) in mix[at..].iter_mut().zip(&rendered) {
                    *to += s * gain;
                }
            }
            at += samples_of(length);
        }
        mix.resize(mix.len().max(at), 0.0);
        mix
    };
    write(&out, &samples)
}

fn write(out: &str, samples: &[f32]) -> Res<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(out, spec)?;
    let pad = RATE as usize / 10;
    let full = 8_388_607.0; // 2^23 - 1
    for _ in 0..pad {
        wav.write_sample(0i32)?;
    }
    for s in samples {
        wav.write_sample((s.clamp(-1.0, 1.0) * full) as i32)?;
    }
    for _ in 0..pad {
        wav.write_sample(0i32)?;
    }
    wav.finalize()?;
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    eprintln!(
        "{out}: {:.2} s, peak {:.1} dBFS",
        samples.len() as f64 / f64::from(RATE),
        20.0 * peak.log10()
    );
    Ok(())
}
