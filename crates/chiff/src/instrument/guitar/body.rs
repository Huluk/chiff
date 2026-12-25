//! The guitar's body: its lowest modes one by one, above them many spread
//! ones.

use crate::math;
use crate::random::Random;
use crate::synth::body::Soundboard;
use crate::synth::filters::{Angle, Biquad, resonator, response_on};
use crate::synth::modal_string::HIGHEST_PARTIAL;

use super::kinds::Mode;

/// How many modes are spread evenly over the logarithm of the frequency
/// from [`SPREAD_FROM`] to [`SPREAD_TO`] Hz, each somewhere in its share of
/// it.
const SPREAD: u32 = 28;
const SPREAD_FROM: f64 = 450.0;
const SPREAD_TO: f64 = 7000.0;

/// Their quality: Richardson gives 20 to 60 for classical guitars.
const SPREAD_Q: f64 = 35.0;

/// The most a spread mode adds to the direct sound, as a share of it.
const SPREAD_GAIN: f64 = 0.5;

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
        let mut random = Random::new(11);
        for j in 0..SPREAD {
            let place = (f64::from(j) + random.next_double()) / f64::from(SPREAD);
            let hz = SPREAD_FROM * math::pow(SPREAD_TO / SPREAD_FROM, place);
            let size = SPREAD_GAIN * (0.5 + 0.5 * random.next_double());
            let peak = if random.next_bool() { size } else { -size };
            if hz < below {
                resonators.push(resonator(hz, hz / SPREAD_Q, rate, Some(peak)));
            }
        }
        Body {
            rate,
            board: Soundboard::of(rate, resonators).ending(),
            low,
        }
    }

    /// How strongly the body radiates a partial at `hz`, and the gain that
    /// halves in dB what the spread modes do to it: with all of it,
    /// neighbouring notes jump in brightness as their partials meet or
    /// miss a mode.
    pub(super) fn gains_at(&self, hz: f64) -> (f64, f64) {
        let angle = Angle::at(hz, self.rate);
        let sum = |filters: &[Biquad]| {
            filters.iter().fold((0.0, 0.0), |(re, im), &filter| {
                let (a, b) = response_on(filter, angle);
                (re + a, im + b)
            })
        };
        let (low, spread) = self.board.resonators.split_at(self.low);
        let (low, spread) = (sum(low), sum(spread));
        let size = |re: f64, im: f64| math::sqrt(re * re + im * im);
        (
            size(1.0 + low.0 + spread.0, low.1 + spread.1),
            1.0 / math::sqrt(size(1.0 + spread.0, spread.1)),
        )
    }
}
