//! What comes back from a room after a click, made of its few measured
//! numbers: noise that falls in each octave as the room does, another on the
//! left than on the right.

use core::f64::consts::{LN_10, PI};
use core::fmt;

use super::fft::Fft;
use super::recorded::{BANDS, Recorded};
use crate::random::Random;
use crate::signal::from_db;

/// When the first of it comes back, and over how long it swells in, in s.
const FIRST: f64 = 0.004;
const SWELL: f64 = 0.03;

/// How much longer it is kept than the longest octave takes to fall by 60 dB,
/// and the share of that over which it is faded out.
const KEPT: f64 = 1.2;
const FADED: f64 = 0.1;

/// The middle of the lowest octave measured, in Hz.
const LOWEST: f64 = 125.0;

/// Below 65 Hz it falls, to nothing at 25 Hz, where the recordings hold noise.
const BOTTOM: (f64, f64) = (25.0, 65.0);

/// The octaves whose energy tells how much louder a room makes a held note.
const HEARD: core::ops::Range<usize> = 1..5;

const SEED: i64 = 20_261_229;

/// The tail at a sample rate, in blocks as [`super::Reverb`] takes them.
pub(crate) struct Tail {
    /// Samples in a block.
    pub(crate) block: usize,
    /// Its length in samples.
    pub(crate) samples: usize,
    pub(super) fft: Fft,
    /// The left and the right one, block by block.
    pub(super) sides: [Spectra; 2],
    /// How many frequencies of each block still ring, from 0 up.
    pub(super) ringing: Vec<usize>,
}

/// Spectra of blocks of real samples, each as long as [`Tail::half`]: their
/// frequencies from 0 to half the rate.
#[derive(Clone)]
pub(super) struct Spectra {
    pub(super) re: Vec<f32>,
    pub(super) im: Vec<f32>,
}

impl Spectra {
    pub(super) fn new(length: usize) -> Spectra {
        Spectra {
            re: vec![0.0; length],
            im: vec![0.0; length],
        }
    }
}

impl Recorded {
    /// What `values` are at `hz`: between two octaves in a line, outside as the
    /// last one.
    fn at(values: &[f64; BANDS], hz: f64) -> f64 {
        let place = (hz.max(1.0) / LOWEST).log2().clamp(0.0, (BANDS - 1) as f64);
        let below = (place as usize).min(BANDS - 2);
        let share = place - below as f64;
        values[below] + (values[below + 1] - values[below]) * share
    }

    /// The energy of all that comes back against that of the sound itself, for
    /// sounds of notes.
    pub(in crate::timeline) fn power(&self) -> f64 {
        let power = |db: &f64| from_db(*db).powi(2);
        self.late_db[HEARD].iter().map(power).sum::<f64>() / HEARD.len() as f64
    }

    /// The amplitude of its noise at `hz` as it would be with the sound itself,
    /// and how fast it falls, per s.
    fn noise(&self, hz: f64, sample_rate: f64) -> (f64, f64) {
        let fall = 3.0 * LN_10 / Recorded::at(&self.decay, hz);
        // The energy of noise of 1 that falls so.
        let energy = sample_rate / (2.0 * fall);
        (self.late(hz) / energy.sqrt(), fall)
    }

    /// The amplitude of all that comes back at `hz` against the sound itself.
    pub(in crate::timeline) fn late(&self, hz: f64) -> f64 {
        let highest = LOWEST * f64::from(1 << (BANDS - 1));
        let edges = ((hz - BOTTOM.0) / (BOTTOM.1 - BOTTOM.0)).clamp(0.0, 1.0)
            * (highest / hz.max(highest)).powi(2);
        from_db(Recorded::at(&self.late_db, hz)) * edges
    }
}

impl Tail {
    pub(crate) fn new(recorded: &Recorded, sample_rate: u32) -> Tail {
        let block = block_of(sample_rate);
        let (left, right) = sides(recorded, sample_rate);
        let samples = left.len();
        let blocks = samples.div_ceil(block);
        let hz = |cycles: usize| cycles as f64 * f64::from(sample_rate) / (2 * block) as f64;
        let rings = |cycles: usize| KEPT * Recorded::at(&recorded.decay, hz(cycles));
        let ringing = |b: usize| {
            let since = (b * block) as f64 / f64::from(sample_rate);
            let last = (0..=block).rev().find(|&cycles| rings(cycles) > since);
            last.map_or(0, |last| last + 1)
        };
        let mut tail = Tail {
            block,
            samples,
            fft: Fft::new(2 * block),
            sides: [&left, &right].map(|_| Spectra::new(blocks * (block + 1))),
            ringing: (0..blocks).map(ringing).collect(),
        };
        let mut work = [vec![0.0; 2 * block], vec![0.0; 2 * block]];
        for (side, samples) in [left, right].iter().enumerate() {
            for (b, samples) in samples.chunks(block).enumerate() {
                tail.fft
                    .spectrum(samples, &mut work, &mut tail.sides[side], b);
            }
        }
        tail
    }

    /// The length of a block's spectrum.
    pub(super) fn half(&self) -> usize {
        self.block + 1
    }

    /// How many blocks it has.
    pub(super) fn blocks(&self) -> usize {
        self.samples.div_ceil(self.block)
    }

    /// The first sample of the sum that sample `from` depends on.
    pub(crate) fn reach(&self, from: u64) -> u64 {
        let block = self.block as u64;
        (from / block).saturating_sub(self.blocks() as u64) * block
    }

    /// The sample up to which whole blocks can be mixed where the sum is known
    /// up to `at`.
    pub(crate) fn whole(&self, at: u64) -> u64 {
        at - at % self.block as u64
    }
}

/// Samples mixed at once: a power of two, some 16 to 32 ms.
fn block_of(sample_rate: u32) -> usize {
    (sample_rate as usize / 50).next_power_of_two()
}

/// What comes back on the left and on the right of a click of 1.
///
/// Noise in windows that overlap by half, the spectrum of each formed as the
/// room sounds at the middle of it.
pub(crate) fn sides(recorded: &Recorded, sample_rate: u32) -> (Vec<f64>, Vec<f64>) {
    let rate = f64::from(sample_rate);
    let block = block_of(sample_rate);
    let length = 2 * block;
    let longest = recorded.decay.iter().copied().fold(0.0, f64::max);
    let samples = (KEPT * longest * rate).round() as usize;
    let fft = Fft::new(length);
    let window: Vec<f64> = (0..length)
        .map(|i| (PI * (i as f64 + 0.5) / length as f64).sin())
        .collect();
    // Uniform numbers, whose sum over the spectrum is normal noise of 1.
    let whole = (3.0 / length as f64).sqrt();
    let hop = block as f64 / rate;
    let (mut gains, falls): (Vec<f64>, Vec<f64>) = (0..length)
        .map(|i| {
            let cycles = fft.cycles(i);
            let hz = cycles.min(length - cycles) as f64 * rate / length as f64;
            let (gain, fall) = recorded.noise(hz, rate);
            (whole * gain, (-fall * hop).exp())
        })
        .unzip();
    let mut random = Random::new(SEED);
    let (mut left, mut right) = (vec![0.0; samples], vec![0.0; samples]);
    let (mut re, mut im) = (vec![0.0; length], vec![0.0; length]);
    for middle in (0..samples + block).step_by(block) {
        for (i, gain) in gains.iter_mut().enumerate() {
            re[i] = *gain * (2.0 * random.next_double() - 1.0);
            im[i] = *gain * (2.0 * random.next_double() - 1.0);
            *gain *= falls[i];
        }
        fft.backward(&mut re, &mut im);
        for i in 0..length {
            let Some(at) = (middle + i).checked_sub(block).filter(|&at| at < samples) else {
                continue;
            };
            let swell = ((at as f64 / rate - FIRST) / SWELL).clamp(0.0, 1.0);
            let left_of = (samples - at) as f64 / (FADED * samples as f64);
            let gain = window[i] * swell * left_of.min(1.0);
            left[at] += gain * re[i];
            right[at] += gain * im[i];
        }
    }
    (left, right)
}

impl fmt::Debug for Tail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tail")
            .field("samples", &self.samples)
            .finish_non_exhaustive()
    }
}
