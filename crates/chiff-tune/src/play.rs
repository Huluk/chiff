//! chiff's notes and chords played into a WAV file, for listening.

use crate::{Error, Result};
use chiff::{Chord, Direction, Instrument, Micros, Note, PianoPedal, Pitch, Renderer, Sound};
use std::path::Path;

const RATE: u32 = 48_000;

/// `hz` as a track takes it, whatever the tuning of its session.
pub fn pitch_of(hz: f64) -> Pitch {
    let key = 69.0 + 12.0 * (hz / 440.0).log2();
    let nearest = key.round().clamp(0.0, 127.0);
    Pitch::Exact {
        key: nearest as u8,
        cents: (key - nearest) * 100.0,
    }
}

/// Plays `strokes` of `instrument` one after another, each a note or a chord as
/// `keys:ms`, keys joined by `+`, then as wanted `:emphasis:seed:up`; with
/// `ms` as `held/ms` let go after `held`.
pub fn play(out: &str, instrument: &Instrument, strokes: &[&str]) -> Result<()> {
    play_pedalled(out, instrument, PianoPedal::UP, strokes)
}

/// As [`play`], the piano's pedal at `pedal`.
pub fn play_pedalled(
    out: &str,
    instrument: &Instrument,
    pedal: PianoPedal,
    strokes: &[&str],
) -> Result<()> {
    let failed = |e: chiff::Error| Error::new(e.to_string());
    let mut renderer = Renderer::new(RATE).map_err(failed)?;
    let mut mix: Vec<f32> = vec![0.0; RATE as usize / 10];
    for stroke in strokes {
        let wrong = || Error::new(format!("{stroke}: want keys:ms[:emphasis[:seed[:up]]]"));
        let fields: Vec<&str> = stroke.split(':').collect();
        let number = |i: usize| match fields.get(i) {
            Some(text) => text.parse::<f64>().map_err(|_| wrong()),
            None => Ok(0.0),
        };
        let keys: Vec<u8> = fields[0]
            .split('+')
            .map(|k| k.parse().map_err(|_| wrong()))
            .collect::<Result<_>>()?;
        let time = fields.get(1).ok_or_else(wrong)?;
        let (held, whole) = time
            .split_once('/')
            .map_or((None, *time), |(h, w)| (Some(h), w));
        let ms = |text: &str| {
            text.parse::<i64>()
                .map(|v| Micros(1000 * v))
                .map_err(|_| wrong())
        };
        let length = ms(whole)?;
        let (emphasis, seed) = (number(2)?, number(3)? as u64);
        let mut render = |sound: Sound| renderer.render(&sound).map_err(failed);
        let note = |length| {
            Note::new(instrument.clone(), hz_of(keys[0]), length)
                .emphasis(emphasis)
                .seed(seed)
                .pedal(pedal)
        };
        let samples = match held {
            Some(held) => {
                let held = ms(held)?;
                let mut held_note = render(Sound::Note(note(length)))?.samples;
                held_note.truncate((held.0 * i64::from(RATE) / 1_000_000) as usize);
                held_note.extend(render(Sound::Release(note(held)))?.samples);
                held_note
            }
            None if keys.len() == 1 => render(Sound::Note(note(length)))?.samples,
            None => {
                let hz = keys.iter().map(|&k| hz_of(k)).collect();
                let direction = match fields.get(4) {
                    Some(_) => Direction::Falling,
                    None => Direction::Rising,
                };
                let chord = Chord::new(instrument.clone(), hz, length)
                    .emphasis(vec![emphasis; keys.len()])
                    .direction(direction)
                    .seed(seed)
                    .pedal(pedal);
                render(Sound::Chord(chord))?.samples
            }
        };
        mix.extend(samples);
    }
    mix.extend(vec![0.0; RATE as usize / 10]);
    write_wav(Path::new(out), RATE, &mix)
}

fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// Writes `samples` at `rate` into the WAV file `path`: mono, 24 bits, what
/// lies over full scale clipped.
pub fn write_wav(path: &Path, rate: u32, samples: &[f32]) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let write = || -> std::result::Result<(), hound::Error> {
        let mut wav = hound::WavWriter::create(path, spec)?;
        for &sample in samples {
            let sample = f64::from(sample).clamp(-1.0, 1.0);
            wav.write_sample((sample * 8_388_607.0).round() as i32)?;
        }
        wav.finalize()
    };
    write().map_err(|e| Error::new(format!("{}: {e}", path.display())))
}
