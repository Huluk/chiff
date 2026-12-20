use core::fmt;

use crate::error::Error;
use crate::instrument::{Capability, Instrument, InstrumentKind};
use crate::plain_tone;
use crate::sound::{Note, Onset, Sound};
use crate::time::Micros;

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

/// The longest note.
const MAX_NOTE: Micros = Micros(20_000_000);

/// Renders sounds at one sample rate. Holds its work buffers, so rendering
/// takes `&mut self`; clone one per thread (cheap: the buffers are not
/// copied).
pub struct Renderer {
    sample_rate: u32,
    data: Data,
    scratch: Scratch,
}

/// The work buffers of a [`Renderer`].
#[derive(Default)]
pub(crate) struct Scratch {
    pub(crate) values: Vec<f64>,
}

impl Clone for Renderer {
    fn clone(&self) -> Renderer {
        Renderer {
            sample_rate: self.sample_rate,
            data: self.data.clone(),
            scratch: Scratch::default(),
        }
    }
}

/// Equal in sample rate and data; the work buffers do not count.
impl PartialEq for Renderer {
    fn eq(&self, other: &Renderer) -> bool {
        self.sample_rate == other.sample_rate && self.data == other.data
    }
}

impl fmt::Debug for Renderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Renderer")
            .field("sample_rate", &self.sample_rate)
            .field("data", &self.data)
            .finish_non_exhaustive()
    }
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
            scratch: Scratch::default(),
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
        match sound {
            Sound::Note(note) => match note.instrument {
                Instrument::PlainTone(_) => {
                    self.check_note(note)?;
                    Ok(plain_tone::render(
                        note.hz,
                        note.length,
                        self.sample_rate,
                        &mut self.scratch,
                        out,
                    ))
                }
                _ => Err(unsupported(&note.instrument, Capability::Note)),
            },
            Sound::Run(run) => Err(unsupported(&run.instrument, Capability::Run)),
            Sound::Chord(chord) => Err(unsupported(&chord.instrument, Capability::Chord)),
        }
    }

    /// Whether `hz` is a pitch from 1 Hz that `instrument` renders at the
    /// sample rate: below the highest its model states.
    fn check_pitch(
        &self,
        instrument: &Instrument,
        hz: f64,
        at: Option<usize>,
    ) -> Result<(), Error> {
        let below = |limit: f64| (1.0..limit).contains(&hz);
        let half_rate = f64::from(self.sample_rate) / 2.0;
        let renders = match instrument.kind() {
            // Below half the sample rate.
            InstrumentKind::PlainTone => below(plain_tone::pitch_limit(self.sample_rate)),
            // Below half the sample rate: its model will state its limit
            // when ported.
            InstrumentKind::Piano => below(half_rate),
            // Below half the sample rate: its model will state its limit
            // when ported.
            InstrumentKind::Harp => below(half_rate),
            // Below half the sample rate: its model will state its limit
            // when ported.
            InstrumentKind::Harpsichord => below(half_rate),
            // Below half the sample rate: its model will state its limit
            // when ported.
            InstrumentKind::Guitar => below(half_rate),
            // Below half the sample rate: its model will state its limit
            // when ported.
            InstrumentKind::Flute => below(half_rate),
            // Below half the sample rate: its model will state its limit
            // when ported.
            InstrumentKind::Clarinet => below(half_rate),
        };
        if !renders {
            return Err(Error::InvalidPitch { hz, at });
        }
        Ok(())
    }

    /// Whether `note` can be rendered: its onset supported first, then its
    /// pitch, length and onset in that order.
    fn check_note(&self, note: &Note) -> Result<(), Error> {
        let tongued = match note.onset {
            Onset::Natural => None,
            Onset::Tongued { attack_fraction } => Some(attack_fraction),
        };
        if tongued.is_some() && !note.instrument.supports(Capability::Tongued) {
            return Err(unsupported(&note.instrument, Capability::Tongued));
        }
        self.check_pitch(&note.instrument, note.hz, None)?;
        if note.length.0 <= 0 || note.length > MAX_NOTE {
            return Err(Error::InvalidLength {
                length: note.length,
                at: None,
            });
        }
        match tongued {
            Some(attack_fraction) if !(attack_fraction > 0.0 && attack_fraction <= 1.0) => {
                Err(Error::InvalidOnset {
                    attack_fraction,
                    at: None,
                })
            }
            _ => Ok(()),
        }
    }
}

fn unsupported(instrument: &Instrument, what: Capability) -> Error {
    Error::Unsupported {
        instrument: instrument.kind(),
        what,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{
        Clarinet, Flute, Guitar, Harp, Harpsichord, InstrumentKind, Piano, PlainTone,
    };
    use crate::sound::{Chord, Run, Step};

    /// The largest f64 below 1.0.
    const BELOW_ONE: f64 = 1.0 - f64::EPSILON / 2.0;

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
        let plain_tone = Instrument::PlainTone(PlainTone::default());
        let note = |hz, micros| Sound::Note(Note::new(plain_tone.clone(), hz, Micros(micros)));
        let unsupported = |instrument, what| Error::Unsupported { instrument, what };
        let invalid_pitch = |hz| Error::InvalidPitch { hz, at: None };
        let invalid_length = |micros| Error::InvalidLength {
            length: Micros(micros),
            at: None,
        };
        let cases = [
            (
                Sound::Note(Note::new(piano.clone(), 440.0, Micros(1000))),
                unsupported(InstrumentKind::Piano, Capability::Note),
            ),
            (
                Sound::Run(Run::new(piano, vec![Step::note(440.0, Micros(1000))])),
                unsupported(InstrumentKind::Piano, Capability::Run),
            ),
            (
                Sound::Chord(Chord::new(plain_tone.clone(), vec![440.0], Micros(1000))),
                unsupported(InstrumentKind::PlainTone, Capability::Chord),
            ),
            (
                Sound::Note(
                    Note::new(plain_tone.clone(), -1.0, Micros(0)).onset(Onset::Tongued {
                        attack_fraction: 1.0,
                    }),
                ),
                unsupported(InstrumentKind::PlainTone, Capability::Tongued),
            ),
            (note(0.0, 1000), invalid_pitch(0.0)),
            (note(-0.0, 1000), invalid_pitch(-0.0)),
            (note(-440.0, 1000), invalid_pitch(-440.0)),
            (note(1e-307, 1000), invalid_pitch(1e-307)),
            (note(f64::INFINITY, 1000), invalid_pitch(f64::INFINITY)),
            (
                note(f64::NEG_INFINITY, 1000),
                invalid_pitch(f64::NEG_INFINITY),
            ),
            (note(24_000.0, 1000), invalid_pitch(24_000.0)),
            (note(440.0, 0), invalid_length(0)),
            (note(440.0, 20_000_001), invalid_length(20_000_001)),
        ];
        let unported = [
            Instrument::Harp(Harp::default()),
            Instrument::Harpsichord(Harpsichord::default()),
            Instrument::Guitar(Guitar::default()),
            Instrument::Flute(Flute::default()),
            Instrument::Clarinet(Clarinet::default()),
        ]
        .map(|instrument| {
            let error = unsupported(instrument.kind(), Capability::Note);
            (
                Sound::Note(Note::new(instrument, 440.0, Micros(1000))),
                error,
            )
        });
        for (sound, error) in cases.into_iter().chain(unported) {
            assert_eq!(renderer.render_into(&sound, &mut out), Err(error));
        }
        assert!(matches!(
            renderer.render_into(&note(f64::NAN, 1000), &mut out),
            Err(Error::InvalidPitch { hz, at: None }) if hz.is_nan()
        ));
        assert_eq!(out, [0.5]);
    }

    #[test]
    fn renders_from_one_hz() {
        let plain_tone = Instrument::PlainTone(PlainTone::default());
        let note = |hz| Sound::Note(Note::new(plain_tone.clone(), hz, Micros(1000)));
        let mut renderer = Renderer::new(48_000).unwrap();
        let lowest = renderer.render(&note(1.0)).unwrap().samples;
        assert_eq!(lowest.len(), 48);
        assert!(lowest.iter().all(|s| s.is_finite()));
        assert_eq!(
            renderer.render(&note(BELOW_ONE)),
            Err(Error::InvalidPitch {
                hz: BELOW_ONE,
                at: None
            })
        );
    }

    #[test]
    fn appends() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let note = Sound::Note(Note::new(
            Instrument::PlainTone(PlainTone::default()),
            23_999.0,
            Micros(20_000_000),
        ));
        let alone = renderer.render(&note).unwrap();
        assert_eq!(alone.sample_rate, 48_000);
        assert_eq!(alone.samples.len(), 960_000);
        let mut out = vec![0.5];
        assert_eq!(renderer.clone().render_into(&note, &mut out), Ok(960_000));
        assert_eq!(out[0], 0.5);
        assert_eq!(out[1..], alone.samples);
    }

    #[test]
    fn renders_again_as_new() {
        let plain_tone = || Instrument::PlainTone(PlainTone::default());
        let long = Sound::Note(Note::new(plain_tone(), 220.0, Micros(500_000)));
        let short = Sound::Note(Note::new(plain_tone(), 440.0, Micros(30_000)).seed(7));
        let fresh = |sound| Renderer::new(44_100).unwrap().render(sound).unwrap();
        let mut renderer = Renderer::new(44_100).unwrap();
        assert_eq!(renderer.render(&long).unwrap(), fresh(&long));
        assert_eq!(renderer.render(&short).unwrap(), fresh(&short));
        assert_eq!(renderer.render(&long).unwrap(), fresh(&long));
        let unseeded = Sound::Note(Note::new(plain_tone(), 440.0, Micros(30_000)));
        assert_eq!(fresh(&short), fresh(&unseeded));
    }

    #[test]
    fn compares_and_shows_without_its_buffers() {
        let mut used = Renderer::new(44_100).unwrap().with_data(Data::default());
        used.render(&Sound::Note(Note::new(
            Instrument::PlainTone(PlainTone::default()),
            440.0,
            Micros(1000),
        )))
        .unwrap();
        assert_eq!(used, Renderer::new(44_100).unwrap());
        assert_ne!(used, Renderer::new(48_000).unwrap());
        assert_eq!(
            format!("{used:?}"),
            "Renderer { sample_rate: 44100, data: Data, .. }"
        );
    }
}
