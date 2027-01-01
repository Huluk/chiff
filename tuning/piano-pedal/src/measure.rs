//! How much more the partials of a note fall, its key let go, with the pedal partly
//! down than all the way.

use chiff_tune::measure::spectrum::{hann, power_spectrum};
use core::f64::consts::PI;
use serde::{Deserialize, Serialize};

/// The pedal comes up 1 s after the key. Levels are read at these times after the key
/// is let go, in s, against that so long before.
pub const TIMES: [f64; 13] = [
    0.0, 0.05, 0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.88,
];
const BEFORE: f64 = 0.1;

/// The window of a level in s.
const WINDOW: f64 = 0.06;

/// Partials are read up to this number and to here in Hz, where they stand no more
/// than so many dB below full scale as the key is let go.
const PARTIALS: u32 = 12;
const HIGHEST: f64 = 5000.0;
const FAINTEST: f64 = -75.0;

/// Where in the held note its partials are looked for, after the strike in s, and
/// the size of the transform.
const HEARD: f64 = 0.15;
const SPAN: usize = 1 << 15;

/// One strike: `samples` of one note, its key let go at `let_go` s after them.
pub struct Strike<'a> {
    pub samples: &'a [f64],
    pub rate: f64,
    pub let_go: f64,
}

/// One partial of a note, its fall with the pedal partly down less that with it all
/// the way down, in dB at [`TIMES`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fall {
    pub key: u8,
    /// How far down the pedal is, in per cent.
    pub depth: u8,
    pub partial: u32,
    pub db: Vec<f64>,
}

pub fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

impl Strike<'_> {
    /// The levels in dB of partial `n` of the string at `hz` as its key is let go
    /// and at [`TIMES`] against that.
    fn falls(&self, n: f64, hz: f64) -> Option<(f64, Vec<f64>)> {
        let b = tune_piano::stiffness(hz);
        let place = n * hz * ((1.0 + b * n * n) / (1.0 + b)).sqrt();
        let reach = (0.01 * place).min(0.3 * hz);
        let from = (HEARD * self.rate) as isize;
        let power = power_spectrum(self.samples, from, SPAN, 4 * SPAN);
        let bin = |hz: f64| (hz * (4 * SPAN) as f64 / self.rate) as usize;
        let near = bin(place - reach)..bin(place + reach) + 1;
        let loudest = near.max_by(|&a, &b| power[a].total_cmp(&power[b]))?;
        let at = loudest as f64 * self.rate / (4 * SPAN) as f64;
        let window = hann((WINDOW * self.rate) as usize);
        let sum: f64 = window.iter().sum();
        let level = |time: f64| {
            let from = ((self.let_go + time) * self.rate) as usize;
            let heard = self.samples.get(from..from + window.len())?;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, (x, w)) in heard.iter().zip(&window).enumerate() {
                let turn = 2.0 * PI * at * i as f64 / self.rate;
                re += x * w * turn.cos();
                im += x * w * turn.sin();
            }
            Some(20.0 * (2.0 * re.hypot(im) / sum + 1e-7).log10())
        };
        let start = level(-BEFORE)?;
        let falls = TIMES.iter().map(|&time| Some(level(time)? - start));
        Some((start, falls.collect::<Option<_>>()?))
    }
}

/// How the partials of `key` fall at `depth` against those with the pedal down.
pub fn falls(key: u8, depth: u8, partly: &Strike<'_>, down: &Strike<'_>) -> Vec<Fall> {
    let hz = hz_of(key);
    let read = (1..=PARTIALS).take_while(|n| f64::from(*n) * hz <= HIGHEST);
    read.filter_map(|partial| {
        let (_, partly) = partly.falls(f64::from(partial), hz)?;
        let (start, down) = down.falls(f64::from(partial), hz)?;
        let db = partly.iter().zip(&down).map(|(a, b)| a - b).collect();
        (start >= FAINTEST).then_some(Fall {
            key,
            depth,
            partial,
            db,
        })
    })
    .collect()
}
