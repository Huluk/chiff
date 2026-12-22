//! Short-time power spectra on a grid of seconds, so that files of
//! different rates line up frame by frame without resampling.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

use crate::measure::audio::Audio;
use crate::measure::spectrum::hann;

/// The window and the hop, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Analysis {
    /// The Hann window's length.
    pub window_s: f64,
    /// From one frame's centre to the next.
    pub hop_s: f64,
}

impl Default for Analysis {
    /// 2048 samples at 44.1 kHz (46.4 ms), every 5 ms.
    fn default() -> Self {
        Analysis {
            window_s: 2048.0 / 44_100.0,
            hop_s: 0.005,
        }
    }
}

/// Power spectra of one signal, frame i centred at i × hop.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrogram {
    /// The signal's rate in Hz.
    pub rate: u32,
    /// The transform's length: the window zero-padded to a power of two
    /// at least twice as long.
    pub padded: usize,
    /// Seconds from one frame to the next.
    pub hop_s: f64,
    /// Each frame's power per bin up to half the rate, one-sided and
    /// scaled so that the bins add up to the windowed mean square: a sine
    /// of amplitude a sums to a² / 2.
    pub frames: Vec<Vec<f64>>,
    /// The power a full-scale sine reads in the bin it is centred on.
    pub full_scale: f64,
}

impl Spectrogram {
    /// The frames of `x` at `rate` Hz centred at 0, hop, 2 hop, … before
    /// `seconds`; samples outside `x` count as silence.
    pub fn of(x: &[f64], rate: u32, analysis: &Analysis, seconds: f64) -> Spectrogram {
        let size = ((analysis.window_s * f64::from(rate)).round() as usize).max(2);
        let padded = (2 * size).next_power_of_two();
        let window = hann(size);
        let scale = 1.0 / (padded as f64 * window.iter().map(|w| w * w).sum::<f64>());
        let full_scale = 0.5 * window.iter().sum::<f64>().powi(2) * scale;
        let fft = FftPlanner::new().plan_fft_forward(padded);
        let count = (seconds / analysis.hop_s).ceil().max(0.0) as usize;
        let mut buffer = vec![Complex::new(0.0, 0.0); padded];
        let frames = (0..count)
            .map(|i| {
                let centre = (i as f64 * analysis.hop_s * f64::from(rate)).round() as isize;
                let start = centre - (size / 2) as isize;
                buffer.fill(Complex::new(0.0, 0.0));
                for (n, (slot, w)) in buffer.iter_mut().zip(&window).enumerate() {
                    if let Some(&v) = usize::try_from(start + n as isize)
                        .ok()
                        .and_then(|at| x.get(at))
                    {
                        slot.re = v * w;
                    }
                }
                fft.process(&mut buffer);
                (0..=padded / 2)
                    .map(|k| {
                        let both = if k == 0 || k == padded / 2 { 1.0 } else { 2.0 };
                        buffer[k].norm_sqr() * both * scale
                    })
                    .collect()
            })
            .collect();
        Spectrogram {
            rate,
            padded,
            hop_s: analysis.hop_s,
            frames,
            full_scale,
        }
    }

    /// Hz from one bin to the next.
    pub fn bin_hz(&self) -> f64 {
        f64::from(self.rate) / self.padded as f64
    }

    /// Half the rate: no bins above it.
    pub fn nyquist(&self) -> f64 {
        f64::from(self.rate) / 2.0
    }

    /// The largest power of any bin in any frame.
    pub fn peak(&self) -> f64 {
        self.frames.iter().flatten().copied().fold(0.0, f64::max)
    }

    /// The power of frame `frame` from `lo` to `hi` Hz, each bin
    /// counted by how much of its width (centred on it) lies within; None
    /// where `hi` is above the Nyquist frequency.
    pub fn band(&self, frame: usize, lo: f64, hi: f64) -> Option<f64> {
        if hi > self.nyquist() {
            return None;
        }
        let bins = &self.frames[frame];
        let width = self.bin_hz();
        let first = ((lo / width - 0.5).floor().max(0.0)) as usize;
        let last = ((hi / width + 0.5).ceil() as usize).min(bins.len() - 1);
        Some(
            (first..=last)
                .map(|k| {
                    let (from, to) = ((k as f64 - 0.5) * width, (k as f64 + 0.5) * width);
                    let inside = (to.min(hi) - from.max(lo)).max(0.0) / width;
                    bins[k] * inside
                })
                .sum(),
        )
    }

    /// The power of each harmonic of `f0` in frame `frame`, harmonic k
    /// summed from (k - 0.5) to (k + 0.5) `f0`, from the first up to the
    /// last starting below `top_hz`; None above the Nyquist frequency.
    pub fn harmonics(&self, frame: usize, f0: f64, top_hz: f64) -> Vec<Option<f64>> {
        (1..)
            .map(|k| k as f64 * f0)
            .take_while(|hz| hz - 0.5 * f0 < top_hz)
            .map(|hz| self.band(frame, hz - 0.5 * f0, hz + 0.5 * f0))
            .collect()
    }

    /// What a pixel from `lo` to `hi` Hz shows of frame `frame`: the
    /// loudest bin within, or where none lies within, the power between
    /// the two bins around the middle, interpolated; None above the
    /// Nyquist frequency.
    pub fn pixel(&self, frame: usize, lo: f64, hi: f64) -> Option<f64> {
        let middle = (lo * hi).sqrt();
        if middle > self.nyquist() {
            return None;
        }
        let bins = &self.frames[frame];
        let width = self.bin_hz();
        let first = (lo / width).ceil() as usize;
        let last = ((hi / width).floor() as usize).min(bins.len() - 1);
        if first <= last {
            return Some(bins[first..=last].iter().copied().fold(0.0, f64::max));
        }
        let at = middle / width;
        let k = (at.floor() as usize).min(bins.len() - 2);
        let t = at - k as f64;
        Some(bins[k] * (1.0 - t) + bins[k + 1] * t)
    }
}

/// How inputs of different lengths and rates were brought to one time
/// axis: their common length and what was done, for a person to read.
#[derive(Debug, Clone, PartialEq)]
pub struct Alignment {
    /// The length shown, in seconds: that of the shortest input.
    pub seconds: f64,
    /// One line per adjustment; empty where all match.
    pub notes: Vec<String>,
}

impl Alignment {
    /// The alignment of `inputs`, each with its label, shown up to
    /// `top_hz`.
    pub fn of(inputs: &[(&str, &Audio)], top_hz: f64) -> Alignment {
        let seconds_of = |a: &Audio| a.samples.len() as f64 / f64::from(a.rate);
        let (short, shortest) = inputs
            .iter()
            .map(|(label, a)| (*label, seconds_of(a)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or(("", 0.0));
        let mut notes = Vec::new();
        let longer: Vec<String> = inputs
            .iter()
            .filter(|(_, a)| (seconds_of(a) - shortest) * f64::from(a.rate) >= 1.0)
            .map(|(label, a)| format!("{label} {:.3} s", seconds_of(a)))
            .collect();
        if !longer.is_empty() {
            notes.push(format!(
                "cropped to {shortest:.3} s from the start, the length of {short}: {}",
                longer.join(", ")
            ));
        }
        let rates: Vec<u32> = inputs.iter().map(|(_, a)| a.rate).collect();
        if rates.iter().any(|&r| r != rates[0]) {
            let each: Vec<String> = inputs
                .iter()
                .map(|(label, a)| format!("{label} {} Hz", a.rate))
                .collect();
            notes.push(format!(
                "rates differ ({}): each analysed at its own rate with the same window and hop in seconds, not resampled",
                each.join(", ")
            ));
        }
        for (label, a) in inputs {
            let nyquist = f64::from(a.rate) / 2.0;
            if nyquist < top_hz {
                notes.push(format!("{label}: nothing above {nyquist:.0} Hz"));
            }
        }
        Alignment {
            seconds: shortest,
            notes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::db;

    fn sine(rate: u32, hz: f64, amplitude: f64, seconds: f64) -> Audio {
        let n = (seconds * f64::from(rate)).round() as usize;
        let samples = (0..n)
            .map(|i| {
                amplitude * (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(rate)).sin()
            })
            .collect();
        Audio { samples, rate }
    }

    #[test]
    fn inputs_of_other_lengths_and_rates_line_up_on_seconds() {
        let a = sine(44_100, 1000.0, 0.5, 1.0);
        let b = sine(48_000, 1000.0, 0.5, 1.5);
        let c = sine(22_050, 1000.0, 0.5, 1.0);
        let alignment = Alignment::of(&[("a", &a), ("b", &b), ("c", &c)], 12_000.0);
        assert_eq!(alignment.seconds, 1.0);
        assert_eq!(
            alignment.notes,
            [
                "cropped to 1.000 s from the start, the length of a: b 1.500 s",
                "rates differ (a 44100 Hz, b 48000 Hz, c 22050 Hz): each analysed at its own rate with the same window and hop in seconds, not resampled",
                "c: nothing above 11025 Hz",
            ]
        );
        let same = Alignment::of(&[("a", &a), ("a2", &a)], 12_000.0);
        assert_eq!((same.seconds, same.notes), (1.0, vec![]));

        let analysis = Analysis::default();
        let sa = Spectrogram::of(&a.samples, a.rate, &analysis, alignment.seconds);
        let sb = Spectrogram::of(&b.samples, b.rate, &analysis, alignment.seconds);
        assert_eq!((sa.frames.len(), sb.frames.len()), (200, 200));
        assert_eq!((sa.padded, sb.padded), (4096, 8192));
        for s in [&sa, &sb] {
            let level = db(s.band(100, 891.0, 1122.0).unwrap());
            assert!((level - db(0.125)).abs() < 0.01, "{level}");
        }
        let sc = Spectrogram::of(&c.samples, c.rate, &analysis, alignment.seconds);
        assert_eq!(sc.band(100, 10_000.0, 12_000.0), None);
        assert_eq!(sc.pixel(100, 11_000.0, 11_100.0), None);
    }

    #[test]
    fn harmonics_read_the_power_of_their_block() {
        let (low, high) = (
            sine(44_100, 200.0, 0.5, 0.5),
            sine(44_100, 600.0, 0.25, 0.5),
        );
        let x: Vec<f64> = low
            .samples
            .iter()
            .zip(&high.samples)
            .map(|(a, b)| a + b)
            .collect();
        let s = Spectrogram::of(&x, 44_100, &Analysis::default(), 0.5);
        let h = s.harmonics(50, 200.0, 1000.0);
        assert_eq!(h.len(), 5);
        assert!((db(h[0].unwrap()) - db(0.125)).abs() < 0.01);
        assert!((db(h[2].unwrap()) - db(0.031_25)).abs() < 0.01);
        assert!(db(h[1].unwrap()) < -60.0);
        assert_eq!(s.harmonics(50, 10_000.0, 30_000.0)[2], None);
    }
}
