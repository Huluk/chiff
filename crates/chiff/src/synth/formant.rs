//! Formants: the resonances of a tract.

/// A resonance at `hz` with `bandwidth` in Hz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Formant {
    pub(crate) hz: f64,
    pub(crate) bandwidth: f64,
}
