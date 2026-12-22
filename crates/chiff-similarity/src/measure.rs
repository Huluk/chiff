//! What is measured on a sound: length, level, peak, onset, the pitch at
//! each probe with the power there and below it, the spectral centroid
//! and the level per octave band.

use std::f64::consts::{LN_2, PI};

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// The centres of the octave bands, in Hz; each band spans from half an
/// octave below its centre to half an octave above.
pub const BANDS: [f64; 9] = [
    62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

/// A pitch to find in a stretch of the sound: the partial within 60 cents
/// of `hz`, between `from` and `to` seconds (at least 1024 samples).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    pub hz: f64,
    pub from: f64,
    pub to: f64,
}

/// The measures of one sound.
#[derive(Debug, Clone, PartialEq)]
pub struct Measures {
    pub length_ms: f64,
    /// The largest magnitude, dBFS.
    pub peak_db: f64,
    /// The RMS over the whole sound, dBFS.
    pub level_db: f64,
    /// Where the envelope (5 ms RMS) first comes within 20 dB of its
    /// highest, in ms.
    pub onset_ms: f64,
    /// Per probe, the frequency found in Hz; NaN where the stretch is too
    /// short or holds nothing.
    pub pitches: Vec<f64>,
    /// Per probe, the power within 60 cents of its pitch, in dB against
    /// the stretch's: low where the pitch sounds an octave higher, or not.
    pub partials: Vec<f64>,
    /// Per probe, the most power within 60 cents of an octave or a
    /// twelfth below its pitch, in dB against the stretch's: high where
    /// the probe's pitch is a lower note's overtone.
    pub below: Vec<f64>,
    pub centroid_hz: f64,
    /// Per band of [`BANDS`], its power in dB against the whole sound's.
    pub bands: Vec<f64>,
    /// Whether every sample is finite.
    pub finite: bool,
    /// FNV-1a 64 of the samples' bits, little-endian: whether a render is
    /// bit-identical, on one platform.
    pub hash: u64,
}

/// `power` in dB, with a floor far below any signal.
pub fn db(power: f64) -> f64 {
    10.0 * (power + 1e-30).log10()
}

/// `hz` in cents above `reference`.
pub fn cents(hz: f64, reference: f64) -> f64 {
    1200.0 * (hz / reference).ln() / LN_2
}

/// Measures `samples` at `rate`, finding the pitch at each of `probes`.
pub fn measure(samples: &[f32], rate: u32, probes: &[Probe]) -> Measures {
    let finite = samples.iter().all(|s| s.is_finite());
    let values: Vec<f64> = samples
        .iter()
        .map(|&s| if s.is_finite() { f64::from(s) } else { 0.0 })
        .collect();
    let rate_hz = f64::from(rate);
    let mean_square = if values.is_empty() {
        0.0
    } else {
        values.iter().map(|v| v * v).sum::<f64>() / values.len() as f64
    };
    let peak = values.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let (centroid_hz, bands) = spectrum(&values, rate_hz);
    let found: Vec<Found> = probes.iter().map(|p| pitch(&values, rate_hz, p)).collect();
    Measures {
        length_ms: 1000.0 * values.len() as f64 / rate_hz,
        peak_db: db(peak * peak),
        level_db: db(mean_square),
        onset_ms: onset(&values, rate_hz),
        pitches: found.iter().map(|f| f.hz).collect(),
        partials: found.iter().map(|f| f.partial_db).collect(),
        below: found.iter().map(|f| f.below_db).collect(),
        centroid_hz,
        bands,
        finite,
        hash: fnv(samples),
    }
}

/// FNV-1a 64 of the samples' f32 bits, little-endian bytes.
pub fn fnv(samples: &[f32]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in samples.iter().flat_map(|s| s.to_bits().to_le_bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn onset(values: &[f64], rate: f64) -> f64 {
    let window = ((0.005 * rate).round() as usize).max(1);
    let hop = ((0.001 * rate).round() as usize).max(1);
    if values.len() < window {
        return f64::NAN;
    }
    let energies: Vec<f64> = (0..=(values.len() - window) / hop)
        .map(|k| {
            let frame = &values[k * hop..k * hop + window];
            frame.iter().map(|v| v * v).sum::<f64>() / window as f64
        })
        .collect();
    let most = energies.iter().fold(0.0f64, |m, &e| m.max(e));
    if most == 0.0 {
        return f64::NAN;
    }
    let first = energies.iter().position(|&e| e >= most * 0.01).unwrap_or(0);
    1000.0 * (first * hop) as f64 / rate
}

fn hann(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos())
        .collect()
}

/// The power spectrum of `values` windowed by `window`, zero-padded to
/// `fft`'s length: bins 0 to half that.
fn power_spectrum(values: &[f64], window: &[f64], fft: &dyn Fft<f64>) -> Vec<f64> {
    let size = fft.len();
    let mut buffer: Vec<Complex<f64>> = vec![Complex::new(0.0, 0.0); size];
    for (b, (v, w)) in buffer.iter_mut().zip(values.iter().zip(window)) {
        b.re = v * w;
    }
    fft.process(&mut buffer);
    buffer[..=size / 2].iter().map(|c| c.norm_sqr()).collect()
}

/// The spectral centroid and the band levels, from the power averaged
/// over Hann frames of 4096 samples, overlapping by three quarters and
/// reaching past both ends, so that every sample weighs alike, the
/// first and the last too, however short the sound; NaN for silence.
fn spectrum(values: &[f64], rate: f64) -> (f64, Vec<f64>) {
    const SIZE: usize = 4096;
    const HOP: usize = SIZE / 4;
    let window = hann(SIZE);
    let fft = FftPlanner::new().plan_fft_forward(SIZE);
    let mut power = vec![0.0; SIZE / 2 + 1];
    let mut frame = vec![0.0; SIZE];
    let mut start = HOP as isize - SIZE as isize;
    while start < values.len() as isize {
        for (i, f) in frame.iter_mut().enumerate() {
            let at = start + i as isize;
            *f = usize::try_from(at)
                .ok()
                .and_then(|at| values.get(at))
                .copied()
                .unwrap_or(0.0);
        }
        for (p, q) in power.iter_mut().zip(power_spectrum(&frame, &window, &*fft)) {
            *p += q;
        }
        start += HOP as isize;
    }
    let bin_hz = rate / SIZE as f64;
    let total: f64 = power[1..].iter().sum();
    if total == 0.0 {
        return (f64::NAN, vec![f64::NAN; BANDS.len()]);
    }
    let centroid = power
        .iter()
        .enumerate()
        .map(|(k, p)| k as f64 * bin_hz * p)
        .sum::<f64>()
        / total;
    let bands = BANDS
        .iter()
        .map(|&centre| {
            let (low, high) = (centre / 2f64.sqrt(), centre * 2f64.sqrt());
            let band: f64 = power
                .iter()
                .enumerate()
                .filter(|&(k, _)| (low..high).contains(&(k as f64 * bin_hz)))
                .map(|(_, p)| p)
                .sum();
            db(band / total)
        })
        .collect();
    (centroid, bands)
}

/// What a probe found: NaN throughout where its stretch is too short or
/// silent.
struct Found {
    hz: f64,
    partial_db: f64,
    below_db: f64,
}

/// The power-weighted mean frequency within 60 cents of the probe's,
/// from a spectrum zero-padded eightfold: a steady partial's frequency, a
/// vibrato's centre; with the power there and at an octave and a twelfth
/// below.
fn pitch(values: &[f64], rate: f64, probe: &Probe) -> Found {
    let nothing = Found {
        hz: f64::NAN,
        partial_db: f64::NAN,
        below_db: f64::NAN,
    };
    let at = |s: f64| ((s * rate).round().max(0.0) as usize).min(values.len());
    let (from, to) = (at(probe.from), at(probe.to));
    let length = to.saturating_sub(from);
    if length < 1024 {
        return nothing;
    }
    let size = (8 * length).next_power_of_two().min(1 << 21);
    let fft = FftPlanner::new().plan_fft_forward(size);
    let power = power_spectrum(&values[from..to], &hann(length), &*fft);
    let total: f64 = power[1..].iter().sum();
    if total == 0.0 {
        return nothing;
    }
    let bin_hz = rate / size as f64;
    let bin = |hz: f64| ((hz / bin_hz).round() as usize).min(power.len() - 1);
    let wide = 2f64.powf(60.0 / 1200.0);
    let span = |hz: f64| bin(hz / wide)..=bin(hz * wide);
    let within = |hz: f64| power[span(hz)].iter().sum::<f64>();
    let weight = within(probe.hz);
    let hz = span(probe.hz)
        .map(|k| k as f64 * bin_hz * power[k])
        .sum::<f64>()
        / weight;
    Found {
        hz: if weight > 0.0 { hz } else { f64::NAN },
        partial_db: db(weight / total),
        below_db: db(within(probe.hz / 2.0).max(within(probe.hz / 3.0)) / total),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, rate: u32, seconds: f64, amplitude: f64) -> Vec<f32> {
        let n = (seconds * f64::from(rate)) as usize;
        (0..n)
            .map(|i| (amplitude * (2.0 * PI * hz * i as f64 / f64::from(rate)).sin()) as f32)
            .collect()
    }

    #[test]
    fn measures_a_sine() {
        let mut samples = vec![0.0f32; 4410];
        samples.extend(tone(441.3, 44_100, 1.0, 0.5));
        let probe = Probe {
            hz: 440.0,
            from: 0.2,
            to: 1.0,
        };
        let m = measure(&samples, 44_100, &[probe]);
        assert!((m.length_ms - 1100.0).abs() < 1e-9);
        assert!((m.peak_db - db(0.25)).abs() < 0.01, "{}", m.peak_db);
        assert!(
            (m.level_db - db(0.125 / 1.1)).abs() < 0.01,
            "{}",
            m.level_db
        );
        assert!((m.onset_ms - 96.0).abs() <= 2.0, "{}", m.onset_ms);
        assert!(cents(m.pitches[0], 441.3).abs() < 0.05, "{}", m.pitches[0]);
        assert!(m.partials[0] > -0.1, "{:?}", m.partials);
        assert!(m.below[0] < -60.0, "{:?}", m.below);
        assert!(
            cents(m.centroid_hz, 441.3).abs() < 25.0,
            "{}",
            m.centroid_hz
        );
        assert!(m.bands[3] > -0.1, "{:?}", m.bands);
        assert!(m.bands[2] < -30.0, "{:?}", m.bands);
        assert!(m.finite);
    }

    #[test]
    fn tells_a_pitch_from_its_octaves() {
        let probe = Probe {
            hz: 392.0,
            from: 0.0,
            to: 0.1,
        };
        let higher = measure(&tone(784.0, 44_100, 0.1, 0.5), 44_100, &[probe]);
        assert!(higher.partials[0] < -40.0, "{:?}", higher.partials);
        let lower: Vec<f32> = [196.0, 392.0, 588.0]
            .iter()
            .map(|&hz| tone(hz, 44_100, 0.1, 0.3))
            .reduce(|a, b| a.iter().zip(&b).map(|(x, y)| x + y).collect())
            .unwrap();
        let lower = measure(&lower, 44_100, &[probe]);
        assert!(cents(lower.pitches[0], 392.0).abs() < 1.0);
        assert!(lower.below[0] > -10.0, "{:?}", lower.below);
    }

    #[test]
    fn weighs_a_click_at_the_start_as_the_rest() {
        let mut state: u32 = 1;
        let burst: Vec<f32> = (0..132)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                if state & 1 == 0 { 0.5 } else { -0.5 }
            })
            .collect();
        let high = |at: usize| {
            let mut samples = tone(440.0, 44_100, 0.1, 0.5);
            for (s, b) in samples[at..].iter_mut().zip(&burst) {
                *s += b;
            }
            measure(&samples, 44_100, &[]).bands[7]
        };
        let (first, later) = (high(0), high(2000));
        assert!(first > -25.0, "{first}");
        assert!((first - later).abs() < 1.0, "{first} {later}");
    }

    #[test]
    fn finds_nothing_in_too_short_a_stretch_or_silence() {
        let probe = Probe {
            hz: 440.0,
            from: 0.0,
            to: 1.0,
        };
        let short = measure(&tone(440.0, 44_100, 0.02, 0.5), 44_100, &[probe]);
        assert!(short.pitches[0].is_nan() && short.partials[0].is_nan());
        let silent = measure(&[0.0; 44_100], 44_100, &[probe]);
        assert!(silent.pitches[0].is_nan());
        assert!(silent.onset_ms.is_nan());
        assert!(silent.centroid_hz.is_nan() && silent.bands.iter().all(|b| b.is_nan()));
        assert!(silent.level_db < -290.0);
        assert!(measure(&[0.0; 100], 400, &[]).onset_ms.is_nan());
    }
}
