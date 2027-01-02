//! What a picture is made of: a WAV file, or a sound chiff renders the
//! way its example `render_wav` does.

use std::path::Path;

use chiff::{
    Capability, Cello, CelloTechnique, Chord, Clarinet, ClarinetKind, ClarinetSound, Claves, Event,
    Flute, Guitar, GuitarKind, Harp, HarpKind, Harpsichord, HarpsichordRegistration,
    HarpsichordStop, Hit, Instrument, Metronome, Micros, Note, Piano, PianoKind, PianoPedal,
    PlainTone, Renderer, Session, Singer, Sound, Style, Track, TrackNote, Voice,
};

use crate::measure::audio::Audio;
use crate::play::pitch_of;
use crate::{Error, Result, fail};

/// The rate chiff renders at, as `render_wav` does.
pub const RATE: u32 = 48_000;

/// An input with its label: a WAV file by its name without the
/// extension; `chiff:INSTRUMENT[,NOTE…]` rendered, labelled by itself.
pub fn load(spec: &str) -> Result<(String, Audio)> {
    match spec.strip_prefix("chiff:") {
        Some(sound) => Ok((spec.to_string(), render(sound)?)),
        None => {
            let path = Path::new(spec);
            let label = path
                .file_stem()
                .map_or(spec.to_string(), |s| s.to_string_lossy().into_owned());
            let audio = Audio::read_wav(path)?;
            if audio.samples.is_empty() {
                return fail(format!("{spec}: no samples"));
            }
            Ok((label, audio))
        }
    }
}

/// Renders `INSTRUMENT[,NOTE…]` as `render_wav` does, with its 100 ms of
/// silence on either side, at 48 kHz: NOTE is `midi:ms`, a chord
/// `midi+midi:ms`, on the claves and the metronome `hit:ms`; without
/// notes C4 E4 G4 (or four hits of 500 ms).
pub fn render(sound: &str) -> Result<Audio> {
    let mut parts = sound.split(',');
    let name = parts.next().unwrap_or("");
    let (instrument, pedal) = (instrument(name)?, pedal(name));
    let mut given: Vec<String> = parts.map(String::from).collect();
    if given.is_empty() {
        given = if instrument.supports(Capability::Hit) {
            vec!["hit:500".to_string(); 4]
        } else {
            ["60:900", "64:900", "67:1400"].map(String::from).to_vec()
        };
    }
    let notes = notes(&given)?;
    let chiff = |e: chiff::Error| Error::new(format!("chiff:{sound}: {e}"));
    let mut renderer = Renderer::new(RATE).map_err(chiff)?;
    let single = notes.iter().all(|(p, _)| p.len() == 1);
    let samples = if single && notes.len() > 1 && instrument.supports(Capability::Melody) {
        let mut at = Micros(0);
        let note = |(hz, length): &(Vec<f64>, Micros)| {
            let start = at;
            at.0 += length.0;
            Event::Note(TrackNote::new(pitch_of(hz[0]), start, *length))
        };
        let events = notes.iter().map(note).collect();
        let track = Track::new(instrument, Style::Melody, events).pedal(vec![(Micros(0), pedal)]);
        let session = Session::new(RATE).map_err(chiff)?;
        session.render(&track).map_err(chiff)?.samples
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
                let rendered = renderer.render(&sound).map_err(chiff)?.samples;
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
    let pad = vec![0.0; RATE as usize / 10];
    let samples = pad
        .iter()
        .copied()
        .chain(samples.iter().map(|&s| f64::from(s.clamp(-1.0, 1.0))))
        .chain(pad.iter().copied())
        .collect();
    Ok(Audio {
        samples,
        rate: RATE,
    })
}

fn pedal(name: &str) -> PianoPedal {
    match name {
        "piano_pedal" => PianoPedal::DOWN,
        _ => PianoPedal::UP,
    }
}

fn instrument(name: &str) -> Result<Instrument> {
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
        "pizzicato" => Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato)),
        "bass_clarinet" => only(ClarinetKind::Bass),
        "b_flat_clarinet" => only(ClarinetKind::BFlat),
        "male" => Instrument::Voice(Voice::new(Singer::male())),
        "female" => Instrument::Voice(Voice::new(Singer::female())),
        "claves" => Instrument::Claves(Claves::default()),
        "metronome" => Instrument::Metronome(Metronome::default()),
        _ => return fail(format!("unknown instrument {name:?}")),
    })
}

/// Each note's pitches and length.
fn notes(given: &[String]) -> Result<Vec<(Vec<f64>, Micros)>> {
    let number = |s: &str| {
        s.parse::<f64>()
            .map_err(|_| Error::new(format!("{s:?}: not a number")))
    };
    given
        .iter()
        .map(|n| {
            let (pitches, ms) = n
                .split_once(':')
                .ok_or_else(|| Error::new(format!("{n:?}: want midi:ms")))?;
            let ms = ms
                .parse::<i64>()
                .map_err(|_| Error::new(format!("{n:?}: milliseconds")))?;
            let length = Micros::from_millis(ms);
            if pitches == "hit" {
                return Ok((Vec::new(), length));
            }
            let pitches = pitches
                .split('+')
                .map(|m| number(m).map(|m| 440.0 * 2f64.powf((m - 69.0) / 12.0)))
                .collect::<Result<Vec<_>>>()?;
            Ok((pitches, length))
        })
        .collect()
}

fn samples_of(length: Micros) -> usize {
    usize::try_from(length.0.max(0) * i64::from(RATE) / 1_000_000).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_wav_is_refused() {
        let path = crate::cache::tests::scratch("empty-wav").join("empty.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        hound::WavWriter::create(&path, spec)
            .unwrap()
            .finalize()
            .unwrap();
        let error = load(path.to_str().unwrap()).unwrap_err();
        assert!(error.to_string().contains("no samples"), "{error}");
    }
}
