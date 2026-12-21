//! The level-1 sounds a plan needs, and their keys.

use core::fmt::{self, Write};

use crate::error::Error;
use crate::instrument::flute;
use crate::instrument::{
    FluteKind, FluteSound, GuitarAttack, GuitarStrings, Instrument, InstrumentKind, revision,
};
use crate::renderer::{Renderer, Samples};
use crate::sound::{Direction, Onset, Sound, Spread};
use crate::synth::render_rate;
use crate::time::{Micros, samples_for};

/// One level-1 sound a plan needs, rendered whole at note loudness, as
/// long as the plan's longest use of it needs: its placements cut and fade
/// it where each note ends. `Clone + Send + Sync`: layers go to render
/// threads, each with its own [`Renderer`].
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    key: LayerKey,
    sound: Sound,
    sample_rate: u32,
    samples: usize,
}

impl Layer {
    /// `sound` at `sample_rate`, its length the one to render.
    pub(crate) fn new(sound: Sound, sample_rate: u32) -> Layer {
        let samples = rendered_samples(&sound, sample_rate);
        Layer {
            key: LayerKey::of(&sound, sample_rate),
            sound,
            sample_rate,
            samples,
        }
    }

    /// What its samples depend on, its length aside.
    pub fn key(&self) -> &LayerKey {
        &self.key
    }

    /// How many samples it renders to.
    pub fn samples(&self) -> usize {
        self.samples
    }

    /// The rate it renders at: its plan's.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Whether it is worth keeping: false for sounds quick to render and
    /// seldom repeated (chords, strokes, notes of the plain tone, the harp,
    /// the guitar and the clarinet).
    pub fn keep(&self) -> bool {
        matches!(
            &self.sound,
            Sound::Note(note) if matches!(
                note.instrument.kind(),
                InstrumentKind::Piano | InstrumentKind::Harpsichord | InstrumentKind::Flute
            )
        )
    }

    pub(crate) fn sound(&self) -> &Sound {
        &self.sound
    }

    /// This layer at least `length` long, rendered for that.
    pub(crate) fn lengthened(self, length: Micros) -> Layer {
        let sound = match self.sound {
            Sound::Note(note) if note.length < length => {
                Sound::Note(crate::Note { length, ..note })
            }
            Sound::Chord(chord) if chord.length < length => {
                Sound::Chord(crate::Chord { length, ..chord })
            }
            sound => sound,
        };
        Layer::new(sound, self.sample_rate)
    }
}

/// What a layer's samples depend on, and nothing else, but its length:
/// equal keys, equal samples, bit for bit, within one chiff build and
/// target, up to where the shorter of two layers of a key fades out (see
/// [`crate::Session`]). In ASCII, of letters, digits, `-` and `_`, two
/// keys never alike. A chord's key grows with its notes and may be longer
/// than the 255 bytes many file systems take for a file's name: a caller
/// naming files by keys shortens long ones, by a hash, say.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerKey(String);

impl LayerKey {
    /// The key as text, as `Display` gives it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LayerKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The mark of the key's format, raised when it changes.
const KEY_FORMAT: &str = "k1";

impl LayerKey {
    /// The key of `sound` at `sample_rate`: the format, the instrument and its
    /// options, its revision, the rate, the kind of sound, the Hz's bits,
    /// a note's tongued onset (none at a fraction of 1, as `Natural`), a
    /// chord's accent, direction and spread, and the seed where the model
    /// uses it; fields apart by `-`, which no field holds.
    fn of(sound: &Sound, sample_rate: u32) -> LayerKey {
        let instrument = match sound {
            Sound::Note(note) => &note.instrument,
            Sound::Chord(chord) => &chord.instrument,
            _ => unreachable!("a layer is a note or a chord"),
        };
        let mut key = format!(
            "{KEY_FORMAT}-{}-r{}-{sample_rate}",
            name(instrument),
            revision(instrument.kind())
        );
        let seed = match sound {
            Sound::Note(note) => {
                let _ = write!(key, "-n-{:016x}", note.hz.to_bits());
                if let Onset::Tongued { attack_fraction } = note.onset
                    && attack_fraction != 1.0
                {
                    let _ = write!(key, "-t{:016x}", attack_fraction.to_bits());
                }
                note.seed
            }
            Sound::Chord(chord) => {
                key.push_str("-c-");
                bits(&mut key, chord.hz.iter().map(|hz| hz.to_bits()));
                match &chord.accent {
                    Some(accent) => {
                        let _ =
                            write!(key, "-a{}_{:016x}", accent.index, accent.boost_db.to_bits());
                    }
                    None => key.push_str("-a"),
                }
                key.push_str(match chord.direction {
                    Direction::Rising => "-up",
                    Direction::Falling => "-down",
                });
                match &chord.spread {
                    Spread::Natural => key.push_str("-nat"),
                    Spread::Offsets(offsets) => {
                        key.push_str("-o");
                        for (i, offset) in offsets.iter().enumerate() {
                            let _ = write!(key, "{}{}", if i == 0 { "" } else { "_" }, offset.0);
                        }
                    }
                }
                chord.seed
            }
            _ => unreachable!("a layer is a note or a chord"),
        };
        if uses_seed(instrument.kind()) {
            let _ = write!(key, "-s{seed}");
        }
        LayerKey(key)
    }
}

fn bits(key: &mut String, bits: impl Iterator<Item = u64>) {
    for (i, bits) in bits.enumerate() {
        let _ = write!(key, "{}{bits:016x}", if i == 0 { "" } else { "_" });
    }
}

/// The instrument and its options as a key's field.
fn name(instrument: &Instrument) -> String {
    match instrument {
        Instrument::PlainTone(_) => "plain_tone".into(),
        Instrument::Piano(_) => "piano".into(),
        Instrument::Harp(_) => "harp".into(),
        Instrument::Harpsichord(_) => "harpsichord".into(),
        Instrument::Guitar(guitar) => format!(
            "guitar_{}{}",
            match guitar.strings {
                GuitarStrings::Steel => "steel",
                GuitarStrings::Nylon => "nylon",
            },
            match guitar.attack {
                None => "",
                Some(GuitarAttack::Pick) => "_pick",
                Some(GuitarAttack::Finger) => "_finger",
            }
        ),
        Instrument::Flute(flute) => format!(
            "flute_{}_v{:016x}",
            match flute.sound {
                FluteSound::Blend => "blend",
                FluteSound::Only(FluteKind::Bass) => "bass",
                FluteSound::Only(FluteKind::Alto) => "alto",
                FluteSound::Only(FluteKind::Concert) => "concert",
                FluteSound::Only(FluteKind::Piccolo) => "piccolo",
            },
            flute.vibrato.to_bits()
        ),
        Instrument::Clarinet(_) => "clarinet".into(),
        Instrument::Organ(_) | Instrument::Voice(_) => {
            unreachable!("the planner refuses the organ and the voice")
        }
        Instrument::Claves(_) => "claves".into(),
        Instrument::Metronome(_) => "metronome".into(),
    }
}

/// Whether the model's sound depends on the seed.
pub(crate) fn uses_seed(kind: InstrumentKind) -> bool {
    !matches!(
        kind,
        InstrumentKind::PlainTone | InstrumentKind::Harp | InstrumentKind::Metronome
    )
}

/// How many samples `sound` renders to at `sample_rate`: the struck and
/// plucked strings rendered at half an even rate from 32 kHz have twice
/// the samples of their length there; the flute's breath sounds past it.
fn rendered_samples(sound: &Sound, sample_rate: u32) -> usize {
    let (kind, length) = match sound {
        Sound::Note(note) => (note.instrument.kind(), note.length),
        Sound::Chord(chord) => (chord.instrument.kind(), chord.length),
        _ => unreachable!("a layer is a note or a chord"),
    };
    let samples = match kind {
        InstrumentKind::Piano
        | InstrumentKind::Harp
        | InstrumentKind::Harpsichord
        | InstrumentKind::Guitar => {
            let rate = render_rate(sample_rate);
            // parity: 12
            samples_for(length, rate) * i64::from(sample_rate / rate)
        }
        InstrumentKind::Flute => {
            samples_for(length, sample_rate) + samples_for(flute::TAIL, sample_rate)
        }
        _ => samples_for(length, sample_rate),
    };
    samples.max(0) as usize
}

impl Renderer {
    /// `layer` rendered, `layer.samples()` long;
    /// [`Error::InvalidSampleRate`] (of this renderer) if its rate is not the
    /// plan's.
    pub fn render_layer(&mut self, layer: &Layer) -> Result<Samples, Error> {
        if layer.sample_rate != self.sample_rate() {
            return Err(Error::InvalidSampleRate(self.sample_rate()));
        }
        self.render(&layer.sound)
    }
}
