//! Octave and third-octave bands, their levels over time and on average,
//! and the table of average levels.

use super::analysis::{Alignment, Analysis, Spectrogram};
use super::axis::{bark, bark_hz};
use crate::measure::audio::Audio;
use crate::measure::db;

/// Bands of an octave or a third of one, centred on 1000 × 2^(k/n) Hz,
/// or one Bark wide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bands {
    /// Whole octaves.
    Octave,
    /// Thirds of an octave.
    Third,
    /// From k to k + 1 Bark ([`bark`]), from 0 Bark (13 Hz).
    Bark,
}

/// One band: its centre and edges in Hz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    /// The centre: the geometric mean of the edges, for Bark bands the
    /// frequency halfway between them in Bark.
    pub centre: f64,
    /// The lower edge.
    pub lo: f64,
    /// The upper edge.
    pub hi: f64,
}

impl Bands {
    /// What a band is called in a title.
    pub fn name(self) -> &'static str {
        match self {
            Bands::Octave => "octave",
            Bands::Third => "third-octave",
            Bands::Bark => "Bark",
        }
    }

    /// The bands reaching above `lo_hz` with their centre at most
    /// `hi_hz` (Bark bands: starting below `hi_hz`, the last cut there,
    /// the 27 up to about 97 kHz), lowest first.
    pub fn within(self, lo_hz: f64, hi_hz: f64) -> Vec<Band> {
        let n = match self {
            Bands::Octave => 1.0,
            Bands::Third => 3.0,
            Bands::Bark => {
                let band = |k: i32| Band {
                    centre: bark_hz(f64::from(k) + 0.5),
                    lo: bark_hz(f64::from(k)),
                    hi: bark_hz(f64::from(k) + 1.0),
                };
                return (bark(lo_hz).floor().max(0.0) as i32..27)
                    .map(band)
                    .skip_while(|b| b.hi <= lo_hz)
                    .take_while(|b| b.lo < hi_hz)
                    .map(|b| {
                        if b.hi <= hi_hz {
                            return b;
                        }
                        Band {
                            centre: bark_hz(0.5 * (bark(b.lo) + bark(hi_hz))),
                            hi: hi_hz,
                            ..b
                        }
                    })
                    .collect();
            }
        };
        let half = 2f64.powf(0.5 / n);
        let band = |k: i32| {
            let centre = 1000.0 * 2f64.powf(f64::from(k) / n);
            Band {
                centre,
                lo: centre / half,
                hi: centre * half,
            }
        };
        let lowest = (n * (lo_hz / 1000.0).log2()).floor() as i32 - 1;
        (lowest..)
            .map(band)
            .skip_while(|b| b.hi <= lo_hz)
            .take_while(|b| b.centre <= hi_hz)
            .collect()
    }

    /// Where the bands are cut at `hi_hz`, the cut band's whole top.
    pub fn cut_top(self, hi_hz: f64) -> Option<f64> {
        let z = bark(hi_hz);
        (self == Bands::Bark && z.fract() > 1e-9).then(|| bark_hz(z.floor() + 1.0))
    }
}

/// What 0 dB is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reference {
    /// Each input's own: in spectrograms its loudest bin, in bands its
    /// overall level (its mean power summed over all bands), so that
    /// differences show the spectrum's shape, not the gain.
    Own,
    /// In spectrograms one for all inputs, so that their levels compare:
    /// the 99.7th percentile of the bins shown, of the input where it is
    /// highest; in bands as [`Reference::Own`].
    Shared,
    /// A full-scale sine.
    FullScale,
}

/// Inputs on one time axis, analysed alike, the first the reference.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// Each input's label.
    pub labels: Vec<String>,
    /// Each input's spectrogram, over the common length.
    pub spectra: Vec<Spectrogram>,
    /// What 0 dB is.
    pub reference: Reference,
    /// Each input's 0 dB as a power in spectrograms.
    pub zero: Vec<f64>,
    /// Each input's 0 dB as a power in bands.
    pub band_zero: Vec<f64>,
    /// How the inputs were brought to one length.
    pub alignment: Alignment,
    /// Of what kind the bands are.
    pub kind: Bands,
    /// The bands compared.
    pub bands: Vec<Band>,
    /// The frequency the bands stop at.
    pub top_hz: f64,
    /// Levels at or below this many dB under 0 dB count as this.
    pub range_db: f64,
}

impl Comparison {
    /// Compares `inputs` (label and audio, the reference first) over
    /// the bands of `kind` from `lo_hz` to `hi_hz`, each cropped to the
    /// shortest, noting rates whose Nyquist frequency is below `hi_hz`;
    /// levels below `range_db` under `reference` are taken as that floor.
    pub fn of(
        inputs: &[(String, Audio)],
        analysis: &Analysis,
        reference: Reference,
        range_db: f64,
        kind: Bands,
        (lo_hz, hi_hz): (f64, f64),
    ) -> Comparison {
        let labelled: Vec<(&str, &Audio)> = inputs.iter().map(|(l, a)| (l.as_str(), a)).collect();
        let alignment = Alignment::of(&labelled, hi_hz);
        let spectra: Vec<Spectrogram> = inputs
            .iter()
            .map(|(_, a)| {
                let a = cropped(a, alignment.seconds);
                Spectrogram::of(&a.samples, a.rate, analysis, alignment.seconds)
            })
            .collect();
        let shared = spectra
            .iter()
            .map(|s| {
                let bins = s.frames.iter().flat_map(|f| {
                    f.iter()
                        .enumerate()
                        .filter(|(k, _)| (lo_hz..=hi_hz).contains(&(*k as f64 * s.bin_hz())))
                        .map(|(_, p)| *p)
                });
                percentile(bins.collect(), 99.7)
            })
            .fold(0.0, f64::max);
        let zero = spectra
            .iter()
            .map(|s| match reference {
                Reference::Own => s.peak(),
                Reference::Shared => shared,
                Reference::FullScale => s.full_scale,
            })
            .collect();
        let mut c = Comparison {
            labels: inputs.iter().map(|(l, _)| l.clone()).collect(),
            spectra,
            reference,
            zero,
            band_zero: Vec::new(),
            alignment,
            kind,
            bands: Vec::new(),
            top_hz: hi_hz,
            range_db,
        };
        c.bands_from(lo_hz);
        c
    }

    /// Compares over the bands reaching above `lo_hz` instead.
    pub fn bands_from(&mut self, lo_hz: f64) {
        self.bands = self.kind.within(lo_hz, self.top_hz);
        self.band_zero = self
            .spectra
            .iter()
            .map(|s| match self.reference {
                Reference::Own | Reference::Shared => {
                    mean_powers(s, &self.bands).iter().flatten().sum()
                }
                Reference::FullScale => 0.5,
            })
            .collect();
    }

    fn level(&self, input: usize, power: f64) -> f64 {
        level_db(power, self.band_zero[input], self.range_db)
    }

    /// Input `input`'s level per frame and band in dB, None where a band
    /// reaches above its Nyquist frequency.
    pub fn levels(&self, input: usize) -> Vec<Vec<Option<f64>>> {
        let s = &self.spectra[input];
        (0..s.frames.len())
            .map(|f| {
                self.bands
                    .iter()
                    .map(|b| s.band(f, b.lo, b.hi).map(|p| self.level(input, p)))
                    .collect()
            })
            .collect()
    }

    /// Input `input`'s level per band over the whole length: its mean
    /// power, in dB.
    pub fn average(&self, input: usize) -> Vec<Option<f64>> {
        mean_powers(&self.spectra[input], &self.bands)
            .iter()
            .map(|p| p.map(|p| self.level(input, p)))
            .collect()
    }

    /// Input `input` minus the reference, per frame and band, in dB.
    pub fn difference(&self, input: usize) -> Vec<Vec<Option<f64>>> {
        let (render, reference) = (self.levels(input), self.levels(0));
        render
            .iter()
            .zip(&reference)
            .map(|(r, q)| minus(r, q))
            .collect()
    }

    /// The average level of every input per band, then each input's
    /// minus the reference's (named "LABEL - ref").
    pub fn table(&self) -> Table {
        let averages: Vec<Vec<Option<f64>>> =
            (0..self.labels.len()).map(|i| self.average(i)).collect();
        let mut columns: Vec<(String, Vec<Option<f64>>)> = self
            .labels
            .iter()
            .cloned()
            .zip(averages.iter().cloned())
            .collect();
        for (label, levels) in self.labels.iter().zip(&averages).skip(1) {
            columns.push((format!("{label} - ref"), minus(levels, &averages[0])));
        }
        Table {
            bands: self.bands.clone(),
            columns,
        }
    }
}

/// The first `seconds` of `audio`.
pub fn cropped(audio: &Audio, seconds: f64) -> Audio {
    let n = ((seconds * f64::from(audio.rate)).round() as usize).min(audio.samples.len());
    Audio {
        samples: audio.samples[..n].to_vec(),
        rate: audio.rate,
    }
}

/// `power` in dB re `zero`, at least `-range_db`; `-range_db` where
/// `zero` is 0, as for a silent input under its own peak.
pub fn level_db(power: f64, zero: f64, range_db: f64) -> f64 {
    if zero > 0.0 {
        db(power / zero).max(-range_db)
    } else {
        -range_db
    }
}

/// The `p`th percentile of `values` (0 where empty), the nearest
/// rank.
pub fn percentile(mut values: Vec<f64>, p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let at = ((p / 100.0 * (values.len() - 1) as f64).round() as usize).min(values.len() - 1);
    *values.select_nth_unstable_by(at, f64::total_cmp).1
}

/// The mean power of `s` per band over its frames, None above its
/// Nyquist frequency.
fn mean_powers(s: &Spectrogram, bands: &[Band]) -> Vec<Option<f64>> {
    let n = s.frames.len().max(1) as f64;
    bands
        .iter()
        .map(|b| {
            (0..s.frames.len())
                .map(|f| s.band(f, b.lo, b.hi))
                .sum::<Option<f64>>()
                .map(|p| p / n)
        })
        .collect()
}

fn minus(a: &[Option<f64>], b: &[Option<f64>]) -> Vec<Option<f64>> {
    a.iter().zip(b).map(|(a, b)| Some((*a)? - (*b)?)).collect()
}

/// Levels in dB per band, a column per input or difference.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// The rows' bands.
    pub bands: Vec<Band>,
    /// Each column's name and values, None where missing.
    pub columns: Vec<(String, Vec<Option<f64>>)>,
}

impl Table {
    fn rows(&self) -> Vec<Vec<String>> {
        let mut rows = vec![
            ["band_hz", "lo_hz", "hi_hz"]
                .map(String::from)
                .into_iter()
                .chain(self.columns.iter().map(|(name, _)| name.clone()))
                .collect::<Vec<_>>(),
        ];
        for (i, b) in self.bands.iter().enumerate() {
            let mut row = vec![
                format!("{:.0}", b.centre),
                format!("{:.0}", b.lo),
                format!("{:.0}", b.hi),
            ];
            row.extend(
                self.columns
                    .iter()
                    .map(|(_, v)| v[i].map_or("-".to_string(), |v| format!("{v:.1}"))),
            );
            rows.push(row);
        }
        rows
    }

    /// The table as tab-separated values, a header line first.
    pub fn tsv(&self) -> String {
        self.rows().iter().map(|r| r.join("\t") + "\n").collect()
    }

    /// The table in columns padded to line up, for a terminal.
    pub fn text(&self) -> String {
        let rows = self.rows();
        let widths: Vec<usize> = (0..rows[0].len())
            .map(|c| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0))
            .collect();
        rows.iter()
            .map(|r| {
                let cells: Vec<String> = r
                    .iter()
                    .zip(&widths)
                    .map(|(v, w)| format!("{v:>w$}"))
                    .collect();
                cells.join("  ") + "\n"
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustfft::FftPlanner;
    use rustfft::num_complex::Complex;

    const RATE: u32 = 44_100;

    fn compare(inputs: Vec<Vec<f64>>, reference: Reference, bands: Bands) -> Comparison {
        let at_rate = inputs.into_iter().map(|s| (RATE, s)).collect();
        compare_rates(at_rate, reference, bands)
    }

    fn compare_rates(
        inputs: Vec<(u32, Vec<f64>)>,
        reference: Reference,
        bands: Bands,
    ) -> Comparison {
        let inputs: Vec<(String, Audio)> = inputs
            .into_iter()
            .enumerate()
            .map(|(i, (rate, samples))| (format!("in{i}"), Audio { samples, rate }))
            .collect();
        Comparison::of(
            &inputs,
            &Analysis::default(),
            reference,
            120.0,
            bands,
            (50.0, 12_000.0),
        )
    }

    fn tone(rate: u32, hz: f64, amplitude: f64, seconds: f64) -> Vec<f64> {
        let rate = f64::from(rate);
        (0..(seconds * rate).round() as usize)
            .map(|i| amplitude * (2.0 * std::f64::consts::PI * hz * i as f64 / rate).sin())
            .collect()
    }

    #[test]
    fn a_full_scale_sine_reads_0_db_in_the_spectrogram_at_any_rate() {
        for rate in [44_100, 48_000] {
            let c = compare_rates(
                vec![(rate, tone(rate, 1000.0, 1.0, 0.5))],
                Reference::FullScale,
                Bands::Third,
            );
            let level = db(c.spectra[0].peak() / c.zero[0]);
            assert!(level.abs() < 0.1, "{rate} Hz: {level}");
        }
    }

    #[test]
    fn inputs_are_cropped_before_analysis_whatever_their_rate() {
        let mut longer = tone(48_000, 1000.0, 0.25, 1.0);
        longer.extend(tone(48_000, 4000.0, 1.0, 1.0));
        let c = compare_rates(
            vec![(44_100, tone(44_100, 1000.0, 0.25, 1.0)), (48_000, longer)],
            Reference::FullScale,
            Bands::Octave,
        );
        let at = |hz: f64| c.bands.iter().position(|b| b.centre == hz).unwrap();
        let table = c.table();
        let gain = |hz: f64| table.columns[2].1[at(hz)].unwrap();
        assert!(gain(1000.0).abs() < 0.05, "{}", gain(1000.0));
        assert!(gain(4000.0).abs() < 1.0, "{}", gain(4000.0));
        let last = c.difference(1).last().unwrap()[at(4000.0)].unwrap();
        assert!(last.abs() < 1.0, "{last}");
    }

    #[test]
    fn a_silent_input_reads_the_floor_everywhere() {
        let silence = vec![0.0; RATE as usize / 2];
        let c = compare(
            vec![silence.clone(), silence],
            Reference::Own,
            Bands::Octave,
        );
        let table = c.table();
        assert!(table.columns[0].1.iter().all(|l| *l == Some(-120.0)));
        assert!(c.levels(1).iter().flatten().all(|l| *l == Some(-120.0)));
        assert_eq!(level_db(0.0, 0.0, 90.0), -90.0);
    }

    #[test]
    fn tables_print_as_tab_separated_values_and_lined_up_text() {
        let table = Table {
            bands: Bands::Octave.within(700.0, 1000.0),
            columns: vec![
                ("a".to_string(), vec![Some(-3.04), None]),
                ("a - ref".to_string(), vec![Some(0.0), Some(-12.26)]),
            ],
        };
        assert_eq!(
            table.tsv(),
            "band_hz\tlo_hz\thi_hz\ta\ta - ref\n\
             500\t354\t707\t-3.0\t0.0\n\
             1000\t707\t1414\t-\t-12.3\n"
        );
        assert_eq!(
            table.text(),
            "band_hz  lo_hz  hi_hz     a  a - ref\n    \
             500    354    707  -3.0      0.0\n   \
             1000    707   1414     -    -12.3\n"
        );
    }

    #[test]
    fn bands_span_50_hz_to_12_khz_edge_to_edge() {
        let third = Bands::Third.within(50.0, 12_000.0);
        assert_eq!(third.len(), 24);
        assert!((third[0].centre - 49.6).abs() < 0.1);
        assert!((third[13].centre - 1000.0).abs() < 1e-9);
        assert!((third[23].centre - 10_079.4).abs() < 0.1);
        assert!(third.windows(2).all(|w| (w[0].hi - w[1].lo).abs() < 1e-9));
        let octave = Bands::Octave.within(50.0, 12_000.0);
        let centres: Vec<f64> = octave.iter().map(|b| b.centre).collect();
        assert_eq!(
            centres,
            [62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0]
        );
        let bark = Bands::Bark.within(0.0, 4000.0);
        assert_eq!(bark.len(), 18);
        assert!((bark[0].lo - 13.0).abs() < 0.1, "{}", bark[0].lo);
        assert!((bark[8].lo - 914.6).abs() < 0.1, "{}", bark[8].lo);
        assert!((bark[8].centre - 995.4).abs() < 0.1, "{}", bark[8].centre);
        assert_eq!(bark[17].hi, 4000.0);
        assert!((Bands::Bark.cut_top(4000.0).unwrap() - 4386.3).abs() < 0.1);
        assert_eq!(Bands::Third.cut_top(4000.0), None);
        assert!(bark.windows(2).all(|w| (w[0].hi - w[1].lo).abs() < 1e-9));
        let from_f0 = Bands::Bark.within(175.0, 4000.0);
        assert!(from_f0[0].lo <= 175.0 && 175.0 < from_f0[0].hi);
        assert_eq!(Bands::Bark.within(0.0, 1e9).len(), 27);
    }

    #[test]
    fn a_tone_reads_its_level_in_its_band_and_peaks_align() {
        let tone = |a: f64| -> Vec<f64> {
            (0..RATE as usize)
                .map(|i| {
                    a * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / f64::from(RATE)).sin()
                })
                .collect()
        };
        for bands in [Bands::Third, Bands::Bark] {
            let full = compare(vec![tone(0.5), tone(0.25)], Reference::FullScale, bands);
            let k = full
                .bands
                .iter()
                .position(|b| b.lo <= 1000.0 && 1000.0 < b.hi)
                .unwrap();
            let table = full.table();
            let level = table.columns[0].1[k].unwrap();
            assert!((level - -6.02).abs() < 0.15, "{bands:?}: {level}");
            assert!((table.columns[2].1[k].unwrap() - -6.02).abs() < 0.01);
            for (i, l) in table.columns[0].1.iter().enumerate() {
                if i.abs_diff(k) > 1 {
                    assert!(l.unwrap() < level - 30.0, "{bands:?} {i}: {l:?}");
                }
            }
            let peak = compare(vec![tone(0.5), tone(0.25)], Reference::Own, bands);
            let difference = peak.table().columns[2].1[k].unwrap();
            assert!(difference.abs() < 0.01, "{difference}");
            let late = &peak.difference(1)[100];
            assert!(late[k].unwrap().abs() < 0.01);
            let shared = compare(vec![tone(0.5), tone(0.25)], Reference::Shared, bands);
            assert_eq!(shared.zero[0], shared.zero[1]);
            let quieter = db(shared.spectra[1].peak() / shared.spectra[0].peak());
            assert!((quieter - -6.02).abs() < 0.01, "{quieter}");
            assert_eq!(shared.band_zero, peak.band_zero);
        }
        let ranks: Vec<f64> = (1..=1000).map(f64::from).collect();
        assert_eq!(percentile(ranks, 99.7), 997.0);
    }

    #[test]
    fn filtered_noise_reads_its_density_and_the_filters_gain() {
        let mut seed = 1u64;
        let noise: Vec<f64> = (0..4 * RATE as usize)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                0.5 * ((seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0)
            })
            .collect();
        let n = noise.len();
        let mut spectrum: Vec<Complex<f64>> = noise.iter().map(|&v| Complex::new(v, 0.0)).collect();
        let mut planner = FftPlanner::new();
        planner.plan_fft_forward(n).process(&mut spectrum);
        for (k, bin) in spectrum.iter_mut().enumerate() {
            let hz = k.min(n - k) as f64 * f64::from(RATE) / n as f64;
            if hz > 2000.0 {
                *bin *= 2.0;
            }
        }
        planner.plan_fft_inverse(n).process(&mut spectrum);
        let louder: Vec<f64> = spectrum.iter().map(|c| c.re / n as f64).collect();

        let c = compare(vec![noise, louder], Reference::FullScale, Bands::Third);
        let table = c.table();
        let variance = 0.25 / 3.0;
        for (i, b) in c.bands.iter().enumerate() {
            let want = db(variance * (b.hi - b.lo) / (f64::from(RATE) / 2.0) / 0.5);
            let level = table.columns[0].1[i].unwrap();
            if b.centre >= 1000.0 {
                assert!((level - want).abs() < 0.5, "{}: {level} {want}", b.centre);
            }
            let gain = table.columns[2].1[i].unwrap();
            if b.lo > 2500.0 {
                assert!((gain - 6.02).abs() < 0.05, "{}: {gain}", b.centre);
            } else if b.hi < 1600.0 {
                assert!(gain.abs() < 0.05, "{}: {gain}", b.centre);
            }
        }
    }
}
