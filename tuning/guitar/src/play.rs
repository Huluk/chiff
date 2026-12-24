//! chiff's guitars played into a WAV file, for listening.

use crate::notes::hz_of;
use chiff::{
    Chord, Direction, Guitar, GuitarAttack, GuitarKind, Instrument, Micros, Note, Renderer, Sound,
};
use chiff_tune::{Error, Result};

const RATE: u32 = 48_000;

/// `kind` or `kind:attack`, the flat-top where unknown.
pub fn guitar(name: &str) -> Guitar {
    let (kind, attack) = name.split_once(':').unwrap_or((name, ""));
    let guitar = Guitar::default().kind(match kind {
        "arch_top" => GuitarKind::ArchTop,
        "classical" => GuitarKind::Classical,
        _ => GuitarKind::FlatTop,
    });
    match attack {
        "pick" => guitar.attack(GuitarAttack::Pick),
        "finger" => guitar.attack(GuitarAttack::Finger),
        _ => guitar,
    }
}

/// Plays `strokes` one after another, each a note or a chord as
/// `keys:ms`, keys joined by `+`, then as wanted `:emphasis:seed:up`; with
/// `ms` as `held/ms` let go after `held`.
pub fn play(out: &str, name: &str, strokes: &[&str]) -> Result<()> {
    let instrument = Instrument::Guitar(guitar(name));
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
                    .seed(seed);
                render(Sound::Chord(chord))?.samples
            }
        };
        mix.extend(samples);
    }
    mix.extend(vec![0.0; RATE as usize / 10]);
    write(out, &mix).map_err(|e| Error::new(format!("{out}: {e}")))
}

fn write(out: &str, samples: &[f32]) -> std::result::Result<(), hound::Error> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(out, spec)?;
    for &sample in samples {
        wav.write_sample((f64::from(sample) * 8_388_607.0).round() as i32)?;
    }
    wav.finalize()
}
