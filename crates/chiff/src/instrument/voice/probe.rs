//! Local study probe: the voice's fixed constants as values a run can change.
//! Defaults are the constants; never merged.

use std::cell::Cell;

#[derive(Debug, Clone, Copy)]
pub struct Probe {
    pub flutter: f64,
    pub drift: f64,
    pub jitter: f64,
    pub shimmer: f64,
    pub vibrato_tilt: f64,
    pub wander: f64,
    pub opening: f64,
    pub bandwidth: f64,
    pub bandwidth1: f64,
    pub fundamental_share: f64,
    pub puff_db: f64,
    pub jitter_puff: f64,
    pub source_fc: f64,
    pub onset_cents: f64,
    pub onset_glide_ms: f64,
    pub head_mode: f64,
    pub breath_rule: f64,
    pub unsteady_rule: f64,
    pub head_f1: f64,
    pub wide: bool,
}

impl Default for Probe {
    fn default() -> Probe {
        Probe {
            flutter: 0.04,
            drift: 4.0,
            jitter: 12.0,
            shimmer: 0.06,
            vibrato_tilt: 0.2,
            wander: 0.03,
            opening: -1.0,
            bandwidth: 1.0,
            bandwidth1: 1.0,
            fundamental_share: -1.0,
            puff_db: 6.0,
            jitter_puff: 1.0,
            source_fc: 0.0,
            onset_cents: 1.0e9,
            onset_glide_ms: -1.0,
            head_mode: 0.0,
            breath_rule: 1.0,
            unsteady_rule: 1.0,
            head_f1: -1.0,
            wide: false,
        }
    }
}

thread_local! {
    static CURRENT: Cell<Probe> = Cell::new(Probe::default());
}

pub fn set(probe: Probe) {
    CURRENT.with(|c| c.set(probe));
}

pub(super) fn get() -> Probe {
    CURRENT.with(Cell::get)
}
