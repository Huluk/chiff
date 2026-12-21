//! Pitch: the McLeod detector with Tontreffer's settings, and a pitch
//! track at a fixed hop.

use super::{db, parabolic_offset};

/// Frequency limits for the search.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SearchRange {
    /// The lowest pitch searched for, in Hz.
    pub min_hz: f64,
    /// The highest pitch searched for, in Hz.
    pub max_hz: f64,
    /// The lowest note of the voice searched for, if it is one.
    pub voice_low_hz: Option<f64>,
    /// The highest note of the voice searched for, if it is one: a
    /// tie-breaker against harmonic locks above the voice range.
    pub voice_high_hz: Option<f64>,
}

impl SearchRange {
    /// From `min_hz` to `max_hz`, no voice range.
    pub fn new(min_hz: f64, max_hz: f64) -> SearchRange {
        SearchRange {
            min_hz,
            max_hz,
            voice_low_hz: None,
            voice_high_hz: None,
        }
    }
}

/// What the detector found in a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    /// The fundamental in Hz.
    pub hz: f64,
    /// How clearly periodic the frame is, 0 to 1.
    pub clarity: f64,
}

/// McLeod Pitch Method (McLeod, Wyvill: A Smarter Way to Find Pitch,
/// 2005), ported from Tontreffer's `McLeodDetector`: the normalised square
/// difference function (NSDF), its sums in single precision over four lanes
/// as there.
#[derive(Debug, Clone)]
pub struct McLeod {
    rate: u32,
    k: f64,
    nsdf: Vec<f64>,
    lags: LagBuffer,
}

impl McLeod {
    /// Margin by which a harmonic multiple (2x, 3x, 4x lag) must beat the
    /// chosen lag in NSDF to replace it inside the voice range.
    const HARMONIC_MARGIN: f64 = 0.03;

    /// Smaller margin when the chosen lag lies above the voice and the
    /// multiple falls back inside it.
    const ABOVE_VOICE_MARGIN: f64 = 0.005;

    /// A detector of frames of `frame_size` samples at `rate` Hz, choosing
    /// the first key maximum of at least 0.9 times the highest.
    pub fn new(rate: u32, frame_size: usize) -> McLeod {
        McLeod {
            rate,
            k: 0.9,
            nsdf: vec![0.0; frame_size],
            lags: LagBuffer::new(frame_size),
        }
    }

    /// The pitch of `frame`, which has the detector's frame size, within
    /// `range`; None if it has no key maximum there.
    pub fn estimate(&mut self, frame: &[f32], range: &SearchRange) -> Option<Estimate> {
        let n = frame.len();
        assert_eq!(n, self.nsdf.len(), "frame size");
        let rate = f64::from(self.rate);
        let min_lag = (rate / range.max_hz).floor() as usize;
        let max_lag = ((rate / range.min_hz).ceil() as usize).min(n.saturating_sub(2));
        if min_lag < 1 || max_lag <= min_lag {
            return None;
        }
        self.compute_nsdf(frame, max_lag + 1);
        let peaks = self.key_maxima(min_lag, max_lag);
        let highest = peaks.iter().fold(0.0f64, |h, &t| h.max(self.nsdf[t]));
        let tau = *peaks.iter().find(|&&t| self.nsdf[t] >= self.k * highest)?;
        let tau = self.prefer_fundamental(tau, &peaks, range);
        let (a, b, c) = (self.nsdf[tau - 1], self.nsdf[tau], self.nsdf[tau + 1]);
        let offset = parabolic_offset(a, b, c);
        let peak = b - 0.25 * (a - c) * offset;
        Some(Estimate {
            hz: rate / (tau as f64 + offset),
            clarity: peak.clamp(0.0, 1.0),
        })
    }

    /// Parabolically interpolated NSDF height at peak `tau`.
    fn peak_value(&self, tau: usize) -> f64 {
        let (a, b, c) = (self.nsdf[tau - 1], self.nsdf[tau], self.nsdf[tau + 1]);
        b - 0.25 * (a - c) * parabolic_offset(a, b, c)
    }

    /// `tau` replaced by a stronger fundamental peak at 2, 3 or 4 times its
    /// lag, where a formant-boosted harmonic passed `k` times the highest
    /// ahead of the true fundamental.
    fn prefer_fundamental(&self, tau: usize, peaks: &[usize], range: &SearchRange) -> usize {
        let rate = f64::from(self.rate);
        let base = self.peak_value(tau);
        let exact =
            tau as f64 + parabolic_offset(self.nsdf[tau - 1], self.nsdf[tau], self.nsdf[tau + 1]);
        let above_voice = range
            .voice_high_hz
            .is_some_and(|high| rate / exact > high * 2f64.powf(1.0 / 12.0));
        let mut best = tau;
        let mut best_value = base;
        for mult in 2..=4 {
            let target = (exact * f64::from(mult)).round() as i64;
            let tolerance = ((target as f64 * 0.06).round() as i64).max(2);
            for &p in peaks {
                if (p as i64 - target).abs() > tolerance {
                    continue;
                }
                let value = self.peak_value(p);
                if value <= best_value {
                    continue;
                }
                let in_voice = above_voice
                    && range
                        .voice_high_hz
                        .is_some_and(|high| rate / p as f64 <= high)
                    && range
                        .voice_low_hz
                        .is_none_or(|low| rate / p as f64 >= low * 0.94);
                let margin = if in_voice {
                    McLeod::ABOVE_VOICE_MARGIN
                } else {
                    McLeod::HARMONIC_MARGIN
                };
                if value > base + margin {
                    best = p;
                    best_value = value;
                }
            }
        }
        best
    }

    fn compute_nsdf(&mut self, x: &[f32], max_tau: usize) {
        let n = x.len();
        let mut m = 0.0;
        for &v in x {
            m += 2.0 * f64::from(v) * f64::from(v);
        }
        self.lags.load(x);
        for tau in 0..=max_tau {
            if tau > 0 {
                let head = f64::from(x[tau - 1]);
                let tail = f64::from(x[n - tau]);
                m -= head * head + tail * tail;
            }
            let r = self.lags.dot(tau, n - tau);
            self.nsdf[tau] = if m > 1e-12 { 2.0 * r / m } else { 0.0 };
        }
    }

    /// Highest maximum between each positive and the next negative zero
    /// crossing, skipping the lobe at zero lag.
    fn key_maxima(&self, min_tau: usize, max_tau: usize) -> Vec<usize> {
        let nsdf = &self.nsdf;
        let mut peaks = Vec::new();
        let mut in_lobe = false;
        let mut best: Option<usize> = None;
        for tau in 1..=max_tau {
            let (previous, current) = (nsdf[tau - 1], nsdf[tau]);
            if previous < 0.0 && current >= 0.0 {
                in_lobe = true;
                best = None;
            } else if previous > 0.0 && current <= 0.0 {
                if in_lobe && let Some(b) = best.filter(|&b| b >= min_tau) {
                    peaks.push(b);
                }
                in_lobe = false;
            }
            if in_lobe && best.is_none_or(|b| current > nsdf[b]) {
                best = Some(tau);
            }
        }
        if in_lobe && let Some(b) = best.filter(|&b| b >= min_tau && nsdf[b + 1] < nsdf[b]) {
            peaks.push(b);
        }
        peaks
    }
}

/// A frame and copies of it shifted by one to three samples, so sums over
/// the frame and a lagged copy run on four aligned lanes for any lag; the
/// lanes sum in single precision.
#[derive(Debug, Clone)]
struct LagBuffer {
    shifted: [Vec<f32>; 4],
}

impl LagBuffer {
    fn new(capacity: usize) -> LagBuffer {
        let padded = ((capacity + 3) & !3) + 4;
        LagBuffer {
            shifted: std::array::from_fn(|_| vec![0.0; padded]),
        }
    }

    fn load(&mut self, frame: &[f32]) {
        for (s, copy) in self.shifted.iter_mut().enumerate() {
            copy.fill(0.0);
            copy[..frame.len() - s].copy_from_slice(&frame[s..]);
        }
    }

    /// Σ x[j] · x[j + lag] for j < count.
    fn dot(&self, lag: usize, count: usize) -> f64 {
        let a = &self.shifted[0];
        let b = &self.shifted[lag & 3];
        let shift = (lag >> 2) << 2;
        let blocks = count >> 2;
        let mut acc = [0.0f32; 4];
        for i in 0..blocks {
            for (l, sum) in acc.iter_mut().enumerate() {
                *sum += a[4 * i + l] * b[4 * i + shift + l];
            }
        }
        let mut sum = f64::from(acc[0]) + f64::from(acc[1]) + f64::from(acc[2]) + f64::from(acc[3]);
        for j in blocks << 2..count {
            sum += f64::from(a[j]) * f64::from(a[j + lag]);
        }
        sum
    }
}

/// A pitch track: the frames of 2048 samples every `hop` samples, each
/// with its level and its pitch where clear (clarity above 0.5) and no
/// more than 35 dB below the loudest frames (their 98th percentile).
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// Samples from one frame to the next.
    pub hop: usize,
    /// The sample rate in Hz.
    pub rate: u32,
    /// Each frame's pitch in Hz, None where unclear or quiet.
    pub hz: Vec<Option<f64>>,
    /// Each frame's mean power in dB.
    pub level_db: Vec<f64>,
}

impl Track {
    /// Samples in a frame.
    pub const FRAME: usize = 2048;

    /// The track of `x` at `rate` Hz, every `hop` samples, searched in
    /// `range` (Tontreffer's extract: 60 to 1400 Hz).
    pub fn of(x: &[f64], rate: u32, hop: usize, range: &SearchRange) -> Track {
        assert!(hop > 0, "hop");
        let frames = x.len().saturating_sub(Track::FRAME) / hop;
        let mut detector = McLeod::new(rate, Track::FRAME);
        let mut hz = vec![None; frames];
        let mut level_db = vec![0.0; frames];
        let mut frame = vec![0.0f32; Track::FRAME];
        for f in 0..frames {
            let mut sum = 0.0;
            for (i, slot) in frame.iter_mut().enumerate() {
                let v = x[f * hop + i];
                *slot = v as f32;
                sum += v * v;
            }
            level_db[f] = db(sum / Track::FRAME as f64);
            if let Some(e) = detector.estimate(&frame, range)
                && e.clarity > 0.5
            {
                hz[f] = Some(e.hz);
            }
        }
        if frames > 0 {
            let mut loud = level_db.clone();
            loud.sort_by(f64::total_cmp);
            let top = loud[(loud.len() as f64 * 0.98).floor() as usize];
            for (h, &level) in hz.iter_mut().zip(&level_db) {
                if level < top - 35.0 {
                    *h = None;
                }
            }
        }
        Track {
            hop,
            rate,
            hz,
            level_db,
        }
    }

    /// The number of frames.
    pub fn len(&self) -> usize {
        self.hz.len()
    }

    /// Whether the track has no frames.
    pub fn is_empty(&self) -> bool {
        self.hz.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::cents;

    /// Harmonics 1 to 8 at 1/n of `hz`, with the second the loudest.
    fn tone(hz: f64, rate: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                (1..=8)
                    .map(|k| {
                        let level = if k == 2 { 1.5 } else { 1.0 / k as f64 };
                        0.2 * level * (2.0 * std::f64::consts::PI * hz * k as f64 * t).sin()
                    })
                    .sum::<f64>() as f32
            })
            .collect()
    }

    #[test]
    fn finds_the_fundamental_under_a_louder_harmonic() {
        let range = SearchRange::new(60.0, 1400.0);
        let mut detector = McLeod::new(22_050, 2048);
        for hz in [65.0, 110.0, 261.6, 440.0, 1046.5] {
            let e = detector.estimate(&tone(hz, 22_050, 2048), &range).unwrap();
            assert!(cents(e.hz, hz).abs() < 1.0, "{hz}: {}", e.hz);
            assert!(e.clarity > 0.9, "{hz}: {}", e.clarity);
        }
        assert_eq!(detector.estimate(&[0.0; 2048], &range), None);
    }

    #[test]
    fn a_track_drops_unclear_and_quiet_frames() {
        let rate = 22_050;
        let mut x: Vec<f64> = tone(220.0, rate, rate as usize)
            .iter()
            .map(|&v| f64::from(v))
            .collect();
        let mut state = 0x2545_f491_4f6c_dd1du64;
        x.extend((0..rate as usize).map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        }));
        x.extend((0..rate as usize).map(|i| 1e-3 * (i as f64 * 0.0627).sin()));
        let track = Track::of(&x, rate, 221, &SearchRange::new(60.0, 1400.0));
        assert_eq!(track.len(), (x.len() - 2048) / 221);
        let second = |s: usize| &track.hz[s * 100 + 10..(s + 1) * 100 - 10];
        assert!(
            second(0)
                .iter()
                .all(|h| h.is_some_and(|h| cents(h, 220.0).abs() < 1.0))
        );
        assert!(second(1).iter().all(Option::is_none));
        assert!(second(2).iter().all(Option::is_none));
    }
}
