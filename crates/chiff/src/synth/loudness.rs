//! Loudness after ITU-R BS.1770.

use super::filters::{Biquad, filter_on, magnitude_at};
use crate::math;
use crate::signal::{amplitude_db, from_db, peak_of, power_db};
use crate::time::{Micros, samples_for};

/// Loudness in LUFS that every note is set to, over its loudest 400 ms.
pub(crate) const NOTE_LOUDNESS: f64 = -16.0;

/// Highest sample magnitude of a note, −1 dBFS.
pub(crate) const MAX_PEAK: f64 = 0.89;

/// How long a note is measured at least to set its level: one held shorter
/// is as loud as the start of one held this long. Tontreffer's default note
/// length.
pub(crate) const LEVEL_REFERENCE: Micros = Micros(1_500_000);

/// How long after its last string starts a struck or plucked sound, dying
/// away, is loudest at the latest.
const DYING: Micros = Micros(1_000_000);

/// [`with_note_loudness`] of struck or plucked strings, the last starting at
/// `last`: they are loudest while they start, so the rest is not weighed.
pub(crate) fn with_dying_loudness(
    samples: &mut [f32],
    last: Micros,
    rate: u32,
    weighted: &mut Vec<f64>,
) -> f64 {
    let until = samples_for(Micros(last.0.saturating_add(DYING.0)), rate) as usize;
    let start = &samples[..samples.len().min(until)];
    let gain = note_loudness_gain(loudest_of(start, rate, weighted), peak_of(samples));
    scale(samples, gain);
    gain
}

fn scale(samples: &mut [f32], gain: f64) {
    if gain != 1.0 {
        for sample in samples {
            *sample = (f64::from(*sample) * gain) as f32;
        }
    }
}

/// `samples` at `rate` set to note loudness, in place: −16 LUFS over the
/// loudest 400 ms, the peak at most [`MAX_PEAK`]. `weighted` is a work
/// buffer. Gives the gain that took.
pub(crate) fn with_note_loudness(samples: &mut [f32], rate: u32, weighted: &mut Vec<f64>) -> f64 {
    let gain = note_loudness_gain_of(samples, rate, weighted);
    scale(samples, gain);
    gain
}

/// The gain [`with_note_loudness`] scales `samples` at `rate` by: of
/// the f32 samples of a sound, or of an additive tone before its store.
pub(crate) fn note_loudness_gain_of<T: Copy + Into<f64>>(
    samples: &[T],
    rate: u32,
    weighted: &mut Vec<f64>,
) -> f64 {
    note_loudness_gain(loudest_of(samples, rate, weighted), peak_of(samples))
}

/// The gain that sets a sound whose loudest 400 ms are `loudest` LUFS and
/// whose peak is `peak` to note loudness.
pub(crate) fn note_loudness_gain(loudest: f64, peak: f64) -> f64 {
    if !loudest.is_finite() || peak == 0.0 {
        return 1.0;
    }
    math::min(from_db(NOTE_LOUDNESS - loudest), MAX_PEAK / peak)
}

/// The loudness of the loudest 400 ms block of `samples` at `rate`, in
/// LUFS, K-weighted; a sound shorter than a block is one block.
pub(crate) fn loudest_of<T: Copy + Into<f64>>(
    samples: &[T],
    rate: u32,
    weighted: &mut Vec<f64>,
) -> f64 {
    weighted.clear();
    weighted.extend(samples.iter().map(|&s| s.into()));
    for filter in k_weighting(rate) {
        weigh(filter, weighted);
    }
    weighted_loudest(weighted, rate)
}

/// What a weighting filter rings on with after silence counts as silence
/// below this: its square is 0.
const SILENT: f64 = 1e-170;

/// `values` through `filter`, in place, from rest, as
/// [`super::filters::filter_in_place`], but silent where it has rung out
/// after three samples of 0. Otherwise it would ring on through a long
/// silence in numbers so small that a processor takes many times as long
/// over each. A block's energy is the same: what is left out squares to 0.
fn weigh(filter: Biquad, values: &mut [f64]) {
    let Biquad { b0, b1, b2, a1, a2 } = filter;
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0_f64, 0.0_f64);
    for value in values {
        let x = *value;
        let rung_out = x == 0.0 && x1 == 0.0 && x2 == 0.0 && y1.abs() < SILENT && y2.abs() < SILENT;
        let y = if rung_out {
            0.0
        } else {
            b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2
        };
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
        *value = y;
    }
}

/// `samples` at `rate`, K-weighted.
pub(crate) fn weighted(samples: &[f32], rate: u32) -> Vec<f64> {
    let mut weighted: Vec<f64> = samples.iter().map(|&s| s.into()).collect();
    for filter in k_weighting(rate) {
        weigh(filter, &mut weighted);
    }
    weighted
}

/// Loudness in LUFS of a K-weighted signal of `mean_square`.
pub(crate) fn lufs(mean_square: f64) -> f64 {
    -0.691 + power_db(mean_square)
}

/// The mean square of a K-weighted signal of `lufs`.
pub(crate) fn mean_square_of(lufs: f64) -> f64 {
    10f64.powf((lufs + 0.691) / 10.0)
}

/// By what factor K-weighting at `rate` raises the power of a partial, by
/// its Hz.
pub(crate) fn weight_at(rate: u32) -> impl Fn(f64) -> f64 {
    let filters = k_weighting(rate);
    move |hz| {
        let powers = filters.iter().map(|&f| magnitude_at(f, hz, rate).powi(2));
        powers.product()
    }
}

/// The loudness in LUFS of the loudest 400 ms of a sound of K-weighted
/// `powers`, taken `rate` times a second.
pub(crate) fn loudest_of_powers(powers: &[f64], rate: f64) -> f64 {
    let step = (0.1 * rate).round() as usize;
    let slices: Vec<f64> = powers.chunks_exact(step).map(|s| s.iter().sum()).collect();
    let loudest = slices
        .windows(4)
        .map(|block| block.iter().sum())
        .fold(0.0, math::max);
    lufs(loudest / (4 * step) as f64)
}

/// [`loudest_of`] of `x`, already weighted.
fn weighted_loudest(x: &[f64], rate: u32) -> f64 {
    let rate = f64::from(rate);
    let block = x.len().min((0.4 * rate).round() as usize);
    let step = (0.1 * rate).round() as usize;
    let blocks = if block == 4 * step {
        sliced(x, step)
    } else {
        let mut blocks = Vec::new();
        let mut from = 0;
        while from + block <= x.len() {
            blocks.push(energy(x, from, from + block) / block as f64);
            from += step;
        }
        blocks
    };
    match blocks.split_first() {
        None => f64::NAN,
        Some((&first, rest)) => lufs(rest.iter().fold(first, |m, &b| math::max(m, b))),
    }
}

/// Mean squares of the blocks of four slices of `step` samples of `x`, one
/// block starting at each slice: each slice summed once.
fn sliced(x: &[f64], step: usize) -> Vec<f64> {
    let mut slices = Vec::new();
    let mut from = 0;
    while from + step <= x.len() {
        slices.push(energy(x, from, from + step));
        from += step;
    }
    slices
        .windows(4)
        .map(|s| (s[0] + s[1] + s[2] + s[3]) / (4 * step) as f64)
        .collect()
}

/// The sum of the squares of `x` from `from` to `to`.
fn energy(x: &[f64], from: usize, to: usize) -> f64 {
    let mut sum = 0.0;
    for &v in &x[from..to] {
        sum += v * v;
    }
    sum
}

/// The loudness of a sound given in stretches: that of its loudest 400 ms,
/// in steps of 100 ms, as [`loudest_of`] finds it, and its peak.
pub(crate) struct Meter {
    /// Of each channel.
    filters: Vec<[(Biquad, [f64; 4]); 2]>,
    step: usize,
    /// The energy of the last steps, the one under way last.
    steps: [f64; 4],
    /// Samples in the step under way.
    under_way: usize,
    samples: u64,
    all: f64,
    loudest: f64,
    peak: f64,
}

impl Meter {
    pub(crate) fn new(rate: u32, channels: usize) -> Meter {
        Meter {
            filters: vec![k_weighting(rate).map(|filter| (filter, [0.0; 4])); channels],
            step: (0.1 * f64::from(rate)).round() as usize,
            steps: [0.0; 4],
            under_way: 0,
            samples: 0,
            all: 0.0,
            loudest: 0.0,
            peak: 0.0,
        }
    }

    /// Adds `samples`, those of the channels in turns.
    pub(crate) fn add(&mut self, samples: &[f32]) {
        self.peak = math::max(self.peak, peak_of(samples));
        let channels = self.filters.len();
        let mut energies = vec![0.0; samples.len() / channels];
        for (channel, filters) in self.filters.iter_mut().enumerate() {
            let own = samples.iter().skip(channel).step_by(channels);
            let mut weighted: Vec<f64> = own.map(|&s| s.into()).collect();
            for (filter, state) in filters {
                filter_on(*filter, state, &mut weighted);
            }
            for (energy, value) in energies.iter_mut().zip(weighted) {
                *energy += value * value;
            }
        }
        for energy in energies {
            self.all += energy;
            self.steps[3] += energy;
            self.samples += 1;
            self.under_way += 1;
            if self.under_way == self.step {
                if self.samples >= 4 * self.step as u64 {
                    self.loudest = math::max(self.loudest, self.steps.iter().sum());
                }
                self.steps = [self.steps[1], self.steps[2], self.steps[3], 0.0];
                self.under_way = 0;
            }
        }
    }

    /// The loudness in LUFS and the peak in dBFS, negative infinity for
    /// silence.
    pub(crate) fn read(&self) -> (f64, f64) {
        let block = 4 * self.step as u64;
        let mean = if self.samples >= block {
            self.loudest / block as f64
        } else {
            self.all / self.samples.max(1) as f64
        };
        (lufs(mean), amplitude_db(self.peak))
    }
}

/// The K-weighting of ITU-R BS.1770 at `rate`: a shelf of +4 dB above
/// about 1.5 kHz, then a high-pass at 38 Hz, designed for any rate as by
/// pyloudnorm.
fn k_weighting(rate: u32) -> [Biquad; 2] {
    use core::f64::consts::{FRAC_1_SQRT_2, PI};
    let rate = f64::from(rate);
    let a = 10f64.powf(4.0 / 40.0);
    let w = 2.0 * PI * 1500.0 / rate;
    let alpha = w.sin() / (2.0 * FRAC_1_SQRT_2);
    let cos = w.cos();
    let root = 2.0 * a.sqrt() * alpha;
    let a0 = (a + 1.0) - (a - 1.0) * cos + root;
    let shelf = Biquad {
        b0: a * ((a + 1.0) + (a - 1.0) * cos + root) / a0,
        b1: -2.0 * a * ((a - 1.0) + (a + 1.0) * cos) / a0,
        b2: a * ((a + 1.0) + (a - 1.0) * cos - root) / a0,
        a1: 2.0 * ((a - 1.0) - (a + 1.0) * cos) / a0,
        a2: ((a + 1.0) - (a - 1.0) * cos - root) / a0,
    };
    let v = 2.0 * PI * 38.0 / rate;
    let beta = v.sin() / (2.0 * 0.5);
    let c = v.cos();
    let b0 = 1.0 + beta;
    let high_pass = Biquad {
        b0: (1.0 + c) / 2.0 / b0,
        b1: -(1.0 + c) / b0,
        b2: (1.0 + c) / 2.0 / b0,
        a1: -2.0 * c / b0,
        a2: (1.0 - beta) / b0,
    };
    [shelf, high_pass]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{double, fields, int, near};

    const SYNTH: &str = include_str!("../../fixtures/synth.txt");

    /// The fixtures' rough signal: `((i * 7919) % 2001 - 1000) / 1000`.
    fn rough(count: usize) -> impl Iterator<Item = f64> {
        (0..count).map(|i| (((i * 7919) % 2001) as f64 - 1000.0) / 1000.0)
    }

    /// A sound, a silence long enough for the filters to ring out in, and
    /// a sound again: as loud to the bit as with the filters ringing on,
    /// and silent in between.
    #[test]
    fn rings_out_in_a_long_silence() {
        use crate::synth::filters::filter_in_place;
        let rate = 48_000;
        let mut sound: Vec<f64> = rough(30_000).collect();
        sound.extend(vec![0.0; 600_000]);
        sound.extend(rough(9_000).map(|x| 0.3 * x));
        let mut rung_on = sound.clone();
        let mut rung_out = sound.clone();
        for filter in k_weighting(rate) {
            filter_in_place(filter, &mut rung_on);
            weigh(filter, &mut rung_out);
        }
        assert_eq!(rung_on[..60_000], rung_out[..60_000]);
        assert!(rung_out[500_000..630_000].iter().all(|&x| x == 0.0));
        assert!(rung_on[500_000..630_000].iter().any(|&x| x != 0.0));
        let slices = |x: &[f64]| {
            sliced(x, 4800)
                .iter()
                .map(|e| e.to_bits())
                .collect::<Vec<_>>()
        };
        assert_eq!(slices(&rung_on), slices(&rung_out));
        let mut work = Vec::new();
        let loudest = loudest_of(&sound, rate, &mut work);
        assert_eq!(
            loudest.to_bits(),
            weighted_loudest(&rung_on, rate).to_bits()
        );
    }

    #[test]
    fn weights_as_expected() {
        let mut checked = 0;
        for line in fields(SYNTH).filter(|line| line[0] == "filtered") {
            let mut x: Vec<f64> = rough(int(line[2]) as usize).collect();
            for filter in k_weighting(int(line[1]) as u32) {
                weigh(filter, &mut x);
            }
            let case = line[1..3].join(" ");
            assert_eq!(x.len(), line.len() - 3, "{case}");
            for (k, (&got, want)) in x.iter().zip(&line[3..]).enumerate() {
                assert!(near(got, double(want)), "{case}, {k}: {got:e}");
            }
            checked += 1;
        }
        assert_eq!(checked, 1);
    }

    /// In four slices of 100 ms at 44.1 kHz, in
    /// blocks of 400 ms at 11.025 kHz.
    #[test]
    fn finds_the_loudest_as_expected() {
        let mut checked = 0;
        for line in fields(SYNTH).filter(|line| line[0] == "loudest") {
            let x: Vec<f32> = rough(int(line[2]) as usize).map(|v| v as f32).collect();
            let got = loudest_of(&x, int(line[1]) as u32, &mut Vec::new());
            assert!(near(got, double(line[3])), "{}: {got:e}", line.join(" "));
            checked += 1;
        }
        assert_eq!(checked, 3);
    }
}
