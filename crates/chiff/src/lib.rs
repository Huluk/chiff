//! Instrument and voice synthesis. In development.

mod error;
#[cfg(test)]
mod fixtures;
mod instrument;
#[allow(dead_code)]
mod math;
mod plain_tone;
#[allow(dead_code)]
mod random;
mod renderer;
mod signal;
mod sound;
#[allow(dead_code)]
mod synth;
mod time;

pub use error::{DataSet, Error};
pub use instrument::{
    Capability, Clarinet, Flute, FluteKind, FluteSound, Guitar, GuitarAttack, GuitarStrings, Harp,
    Harpsichord, Instrument, InstrumentKind, Piano, PlainTone, revision,
};
pub use renderer::{Data, Renderer, Samples};
pub use sound::{Accent, Chord, Direction, Join, Note, Onset, Run, Sound, Spread, Step, StepNote};
pub use time::{Micros, NotFinite};
