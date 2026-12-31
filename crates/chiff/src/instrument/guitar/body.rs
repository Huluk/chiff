//! The guitar's body: its lowest modes one by one, above them many spread
//! ones.

use crate::synth::body::Soundboard;
use crate::synth::filters::{Angle, Biquad, resonator, response_on};
use crate::synth::modal_string::HIGHEST_PARTIAL;

use super::kinds::Mode;

/// The spread modes, in Hz and what each adds to the direct sound at its peak,
/// as a share of it: drawn once, one in each 28th of the octaves from 450 to
/// 7000 Hz, 0.25 to 0.5 of either sign. The guitars are fitted with them.
const SPREAD: &[(f64, f64)] = &[
    (474.4, 0.346),
    (504.8, -0.267),
    (557.1, -0.464),
    (648.2, 0.472),
    (674.6, -0.488),
    (799.0, 0.374),
    (861.4, -0.270),
    (970.8, 0.422),
    (999.0, 0.387),
    (1188.2, 0.363),
    (1199.8, 0.288),
    (1436.8, 0.369),
    (1526.5, 0.307),
    (1639.8, -0.499),
    (1894.1, 0.308),
    (2011.3, -0.452),
    (2293.2, -0.489),
    (2585.4, -0.422),
    (2853.4, 0.434),
    (3116.5, -0.459),
    (3289.3, 0.276),
    (3683.8, 0.281),
    (3944.6, -0.465),
    (4310.4, -0.333),
    (5059.4, 0.362),
    (5654.9, 0.420),
    (6106.7, 0.437),
    (6644.6, 0.463),
];

/// Their quality: Richardson gives 20 to 60 for classical guitars.
const SPREAD_Q: f64 = 35.0;

pub(super) struct Body {
    rate: u32,
    pub(super) board: Soundboard,
    /// How many of the board's resonators are the lowest modes.
    low: usize,
}

impl Body {
    pub(super) fn new(modes: &[Mode], rate: u32) -> Body {
        let below = HIGHEST_PARTIAL * f64::from(rate);
        let mut resonators: Vec<Biquad> = modes
            .iter()
            .filter(|m| m.hz < below)
            .map(|m| resonator(m.hz, m.hz / m.q, rate, Some(m.gain)))
            .collect();
        let low = resonators.len();
        resonators.extend(
            SPREAD
                .iter()
                .filter(|&&(hz, _)| hz < below)
                .map(|&(hz, peak)| resonator(hz, hz / SPREAD_Q, rate, Some(peak))),
        );
        Body {
            rate,
            board: Soundboard::of(rate, resonators),
            low,
        }
    }

    /// How strongly the body radiates a partial at `hz`, and the gain that
    /// halves in dB what the spread modes do to it: with all of it,
    /// neighbouring notes jump in brightness as their partials meet or
    /// miss a mode.
    pub(super) fn gains_at(&self, hz: f64) -> (f64, f64) {
        let (low, spread) = self.responses_at(hz);
        let size = |re: f64, im: f64| (re * re + im * im).sqrt();
        (
            size(1.0 + low.0 + spread.0, low.1 + spread.1),
            1.0 / size(1.0 + spread.0, spread.1).sqrt(),
        )
    }

    /// By which angle the body turns a partial at `hz`.
    pub(super) fn turns(&self, hz: f64) -> f64 {
        let (low, spread) = self.responses_at(hz);
        (low.1 + spread.1).atan2(1.0 + low.0 + spread.0)
    }

    /// The responses at `hz` of the lowest modes and of the spread ones.
    fn responses_at(&self, hz: f64) -> ((f64, f64), (f64, f64)) {
        let angle = Angle::at(hz, self.rate);
        let sum = |filters: &[Biquad]| {
            filters.iter().fold((0.0, 0.0), |(re, im), &filter| {
                let (a, b) = response_on(filter, angle);
                (re + a, im + b)
            })
        };
        let (low, spread) = self.board.resonators.split_at(self.low);
        (sum(low), sum(spread))
    }
}
