use crate::error::Error;
use crate::instrument::Capability;
use crate::sound::Sound;

/// Measured data from data packages, compiled into them, so `'static`.
/// Empty in the first version.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Data {}

/// One mono sound at note loudness: −16 LUFS over its loudest 400 ms, peak
/// at most 0.89 (−1 dBFS). As long as asked, longer by the instrument's
/// breath tail where it has one.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Samples {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

/// Renders sounds at one sample rate.
#[derive(Debug, Clone, PartialEq)]
pub struct Renderer {
    sample_rate: u32,
    data: Data,
}

impl Renderer {
    /// A renderer at `sample_rate`, 8 000 to 192 000 Hz.
    pub fn new(sample_rate: u32) -> Result<Renderer, Error> {
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(Error::InvalidSampleRate(sample_rate));
        }
        Ok(Renderer {
            sample_rate,
            data: Data::default(),
        })
    }

    pub fn with_data(self, data: Data) -> Renderer {
        Renderer { data, ..self }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn render(&mut self, sound: &Sound) -> Result<Samples, Error> {
        let mut samples = Vec::new();
        self.render_into(sound, &mut samples)?;
        Ok(Samples {
            sample_rate: self.sample_rate,
            samples,
        })
    }

    /// Appends the sound to `out`; returns how many samples it appended.
    /// On error, `out` is as before.
    pub fn render_into(&mut self, sound: &Sound, out: &mut Vec<f32>) -> Result<usize, Error> {
        let _ = out;
        let (instrument, what) = match sound {
            Sound::Note(note) => (&note.instrument, Capability::Note),
            Sound::Run(run) => (&run.instrument, Capability::Run),
            Sound::Chord(chord) => (&chord.instrument, Capability::Chord),
        };
        Err(Error::Unsupported {
            instrument: instrument.kind(),
            what,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{Instrument, InstrumentKind, Piano, Tone};
    use crate::sound::{Chord, Note, Run, Step};
    use crate::time::Micros;

    #[test]
    fn checks_the_rate() {
        assert_eq!(Renderer::new(7_999), Err(Error::InvalidSampleRate(7_999)));
        assert_eq!(
            Renderer::new(192_001),
            Err(Error::InvalidSampleRate(192_001))
        );
        assert_eq!(Renderer::new(8_000).map(|r| r.sample_rate()), Ok(8_000));
        assert_eq!(Renderer::new(192_000).map(|r| r.sample_rate()), Ok(192_000));
    }

    #[test]
    fn leaves_out_as_it_was_on_error() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let mut out = vec![0.5];
        let piano = Instrument::Piano(Piano::default());
        let sounds = [
            Sound::Note(Note::new(piano.clone(), 440.0, Micros(1000))),
            Sound::Run(Run::new(
                piano.clone(),
                vec![Step::note(440.0, Micros(1000))],
            )),
            Sound::Chord(Chord::new(
                Instrument::Tone(Tone::default()),
                vec![440.0],
                Micros(1000),
            )),
        ];
        let wants = [
            (InstrumentKind::Piano, Capability::Note),
            (InstrumentKind::Piano, Capability::Run),
            (InstrumentKind::Tone, Capability::Chord),
        ];
        for (sound, (instrument, what)) in sounds.iter().zip(wants) {
            assert_eq!(
                renderer.render_into(sound, &mut out),
                Err(Error::Unsupported { instrument, what })
            );
        }
        assert_eq!(out, [0.5]);
    }
}
