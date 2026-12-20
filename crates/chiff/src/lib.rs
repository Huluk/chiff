//! Instrument and voice synthesis. In development.

mod error;
#[cfg(test)]
mod fixtures;
mod instrument;
#[allow(dead_code)]
mod math;
#[allow(dead_code)]
mod random;
mod renderer;
mod signal;
mod sound;
mod synth;
mod time;

pub use error::{DataSet, Error};
pub use instrument::{
    Capability, Clarinet, Claves, Flute, FluteKind, FluteSound, Guitar, GuitarAttack,
    GuitarStrings, Harp, Harpsichord, Instrument, InstrumentKind, Metronome, Piano, PlainTone,
    revision,
};
pub use renderer::{Data, Renderer, Samples};
pub use sound::{
    Accent, Chord, Direction, Hit, Join, Note, Onset, Run, Sound, Spread, Step, StepNote, Strength,
};
pub use time::{Micros, NotFinite};
