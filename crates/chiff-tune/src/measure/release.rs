//! Releases of struck and plucked strings: how fast each partial falls
//! once its key is let go, and the noise of the mechanism between the
//! partials; their medians over instruments and regions of the keyboard.
//! chiff's own releases are measured the same way ([`of_chiff`]), so a
//! recipe compares like with like.

use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::path::Path;

use super::audio::Audio;
use super::db;
use super::spectrum::{hann, power_spectrum};
use crate::manifest::Row;
use crate::provenance::Selection;
use crate::recipe::{Corpus, Fields};
use crate::{Result, fail};
use chiff::{Instrument, Micros, Note, Renderer, Sound};

/// The octaves the noise is measured in: each from here to the next, the
/// last to [`TOP`]; in Hz.
pub const OCTAVES: [f64; 7] = [60.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0];

/// The top of the last octave of [`OCTAVES`], in Hz.
pub const TOP: f64 = 8000.0;

/// How an instrument's strings are measured.
#[derive(Debug, Clone, Copy)]
pub struct Strings {
    /// The inharmonicity B of the string at a pitch in Hz: partial h lies
    /// at h f √(1 + B h²).
    pub stiffness: fn(f64) -> f64,
    /// A partial's fall is measured from 3 dB below its peak to this many.
    pub depth: f64,
    /// Which partials count.
    pub clear: Clear,
}

/// By how many dB a partial's peak has to stand above the sound halfway to
/// the next one for its fall to count.
#[derive(Debug, Clone, Copy)]
pub enum Clear {
    /// Above the loudest there: where the mechanism is loud.
    OfLoudest(f64),
    /// Above the median there over the first 0.16 s.
    OfMedian(f64),
}

/// One release measured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    /// Its MIDI key, as it sounds.
    pub key: u8,
    /// Seconds in which each partial found falls by 1/e, once it
    /// is damped.
    pub falls: Vec<f64>,
    /// Noise between the partials over the first 0.25 s in each octave of
    /// [`OCTAVES`], in dB against the first 0.3 s of the note held; empty
    /// where no such note was recorded, None where no bin is clear of the
    /// partials.
    pub noise: Vec<Option<f64>>,
}

/// The release in `file`, of a corpus whose rows are noted `release
/// <key>[ <touch>]` and the same note held `held <key>[ <touch>]`, each
/// instrument in the `singer` column; None for a held note. The first
/// `skipped` seconds do not count for the noise.
pub fn of_row(
    file: &Path,
    row: &Row,
    corpus: &Corpus<'_>,
    strings: &Strings,
    skipped: f64,
) -> Result<Option<Release>> {
    let Some(note) = row.note.strip_prefix("release ") else {
        return Ok(None);
    };
    let Some(key) = note.split(' ').next().and_then(|k| k.parse().ok()) else {
        return fail(format!("{}: no key in its note {:?}", row.path, row.note));
    };
    let release = Audio::read_wav(file)?;
    let held = format!("held {note}");
    let held = corpus
        .manifest
        .rows
        .iter()
        .find(|r| r.singer == row.singer && r.note == held);
    let noise = match held {
        Some(held) => {
            let held = Audio::read_wav(&corpus.file(&held.path)?)?;
            noise(&release, skipped, &held, hz_of(key), strings)
        }
        None => Vec::new(),
    };
    Ok(Some(Release {
        key,
        falls: falls(&release, hz_of(key), strings),
        noise,
    }))
}

/// chiff's release of `instrument` at `key`: the partials' fall let go
/// after 0.4 s, the noise after 8 s, when the strings have died away far
/// enough to leave it clear.
pub fn of_chiff(instrument: &Instrument, key: u8, strings: &Strings) -> Result<Release> {
    const RATE: u32 = 48_000;
    let error = |e: chiff::Error| crate::Error::new(format!("key {key}: {e}"));
    let mut renderer = Renderer::new(RATE).map_err(error)?;
    let hz = hz_of(key);
    let note = |ms| Note::new(instrument.clone(), hz, Micros::from_millis(ms));
    let mut render = |sound: &Sound| -> Result<Audio> {
        let samples = renderer.render(sound).map_err(error)?.samples;
        Ok(Audio {
            samples: samples.iter().map(|&s| f64::from(s)).collect(),
            rate: RATE,
        })
    };
    let held = render(&Sound::Note(note(1600)))?;
    // With 0.2 s of the note before it, which it goes on from.
    let early = {
        let release = render(&Sound::Release(note(400)))?;
        let before = &held.samples[RATE as usize * 35 / 100..RATE as usize * 40 / 100];
        Audio {
            samples: [before, &release.samples].concat(),
            rate: RATE,
        }
    };
    let late = render(&Sound::Release(note(8000)))?;
    Ok(Release {
        key,
        falls: falls(&early, hz, strings),
        noise: noise(&late, 0.0, &held, hz, strings),
    })
}

/// The pitch of `key` in Hz, at A4 = 440 Hz.
fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// `samples` from `lead` seconds before they first pass `share` of their
/// peak.
fn from_onset(audio: &Audio, share: f64, lead: f64) -> &[f64] {
    let x = &audio.samples;
    let peak = x.iter().fold(0.0f64, |p, v| p.max(v.abs()));
    let onset = x.iter().position(|v| v.abs() > share * peak).unwrap_or(0);
    &x[onset.saturating_sub((lead * f64::from(audio.rate)) as usize)..]
}

/// Where partial `h` of a string at `f0` lies.
fn partial(f0: f64, h: u32, strings: &Strings) -> f64 {
    let h = f64::from(h);
    h * f0 * (1.0 + (strings.stiffness)(f0) * h * h).sqrt()
}

/// Seconds to 1/e of each partial up to 7 kHz (the 30th at most) that
/// stands clear of the noise, for a note near `hz`.
fn falls(release: &Audio, hz: f64, strings: &Strings) -> Vec<f64> {
    /// Seconds between two levels of a partial.
    const HOP: f64 = 0.002;
    /// How many levels a partial's peak and the start of its fall lie within.
    const LET_GO_WITHIN: usize = 200;
    /// How many levels the median between the partials is of.
    const BETWEEN: usize = 80;
    let rate = f64::from(release.rate);
    let x = from_onset(release, 0.02, 0.01);
    let x = &x[..x.len().min((3.0 * rate) as usize)];

    let padded = (4 * release.rate as usize).next_power_of_two();
    let span = x.len().min((0.5 * rate) as usize);
    let power = power_spectrum(x, 0, span, padded);
    let bin_hz = rate / padded as f64;
    let bin = |hz: f64| ((hz / bin_hz).round() as usize).min(power.len() - 1);
    let fit = |f0: f64| -> f64 {
        (1..=6)
            .map(|h| db(power[bin(partial(f0, h, strings))]))
            .sum()
    };
    let f0 = (-25..=25)
        .map(|step| hz * 2f64.powf(f64::from(2 * step) / 1200.0))
        .max_by(|&a, &b| fit(a).total_cmp(&fit(b)))
        .unwrap_or(hz);

    let window = hann((f64::max(0.025, 3.5 / f0) * rate) as usize);
    let hop = (HOP * rate) as usize;
    let levels = |hz: f64| -> Vec<f64> {
        let turn: Vec<Complex<f64>> = window
            .iter()
            .enumerate()
            .map(|(i, w)| Complex::from_polar(*w, -TAU * hz * i as f64 / rate))
            .collect();
        (0..x.len().div_ceil(hop))
            .map(|k| {
                let start = (k * hop) as isize - (window.len() / 2) as isize;
                let first = (-start).max(0) as usize;
                let sum: Complex<f64> = x[(start + first as isize) as usize..]
                    .iter()
                    .zip(&turn[first..])
                    .map(|(v, t)| t * v)
                    .sum();
                db(sum.norm_sqr())
            })
            .collect()
    };
    let mut falls = Vec::new();
    for h in 1..=30 {
        let expected = partial(f0, h, strings);
        if expected > 7000.0 {
            break;
        }
        let reach = f64::min(8.0, f0 * 0.25);
        let around = bin(expected - reach)..=bin(expected + reach * (1.0 + f64::from(h) / 10.0));
        let Some(at) = around.max_by(|&a, &b| power[a].total_cmp(&power[b])) else {
            continue;
        };
        let at = at as f64 * bin_hz;
        let level = levels(at);
        let mut between = levels(at + f0 / 2.0);
        between.truncate(LET_GO_WITHIN);
        let above = match strings.clear {
            Clear::OfLoudest(above) => between.iter().copied().reduce(f64::max).map(|b| b + above),
            Clear::OfMedian(above) => {
                middle(&between[..between.len().min(BETWEEN)]).map(|b| b + above)
            }
        };
        let Some((top, &peak)) = level
            .iter()
            .enumerate()
            .take(LET_GO_WITHIN)
            .max_by(|a, b| a.1.total_cmp(b.1))
        else {
            continue;
        };
        if above.is_none_or(|a| peak < a) {
            continue;
        }
        // From the last level near the peak, so that beats before the fall
        // do not count, to the first one far below it.
        let from = level
            .iter()
            .take(LET_GO_WITHIN)
            .rposition(|&l| l > peak - 3.0);
        let from = from.unwrap_or(top);
        let Some(to) = level[from..].iter().position(|&l| l < peak - strings.depth) else {
            continue;
        };
        if let Some(slope) = slope(&level[from..=from + to]) {
            falls.push(-20.0 / std::f64::consts::LN_10 / slope * hop as f64 / rate);
        }
    }
    falls
}

/// The noise of `release` from `skipped` seconds on between the partials
/// of a string at `hz`, in each octave of [`OCTAVES`] in dB against the
/// first 0.3 s of `held`.
fn noise(
    release: &Audio,
    skipped: f64,
    held: &Audio,
    hz: f64,
    strings: &Strings,
) -> Vec<Option<f64>> {
    let mean = |x: &[f64]| x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64;
    let note = from_onset(held, 0.05, 0.005);
    let note = mean(&note[..note.len().min((0.3 * f64::from(held.rate)) as usize)]);

    let rate = f64::from(release.rate);
    let x = &release.samples;
    let x = &x[x.len().min((skipped * rate) as usize)..];
    let span = x.len().min((0.25 * rate) as usize);
    let padded = (2 * release.rate as usize).next_power_of_two();
    let power = power_spectrum(x, 0, span, padded);
    let bin_hz = rate / padded as f64;
    // Power per Hz, one-sided.
    let density = 2.0 / (rate * hann(span).iter().map(|w| w * w).sum::<f64>());
    let clear = f64::min(0.3 * hz, 35.0);
    let mut away = vec![true; power.len()];
    for at in (1..)
        .map(|h| partial(hz, h, strings))
        .take_while(|&at| at < TOP + clear)
    {
        let from = ((at - clear) / bin_hz).ceil() as usize;
        let to = ((at + clear) / bin_hz).floor() as usize;
        for bin in away.iter_mut().take(to + 1).skip(from) {
            *bin = false;
        }
    }
    let tops = OCTAVES[1..].iter().chain([&TOP]);
    OCTAVES
        .iter()
        .zip(tops)
        .map(|(&low, &high)| {
            let bins = (low / bin_hz).ceil() as usize..(high / bin_hz).ceil() as usize;
            let clear: Vec<f64> = bins
                .filter(|&k| k < power.len() && away[k])
                .map(|k| power[k])
                .collect();
            (clear.len() > 5).then(|| {
                let mean = clear.iter().sum::<f64>() / clear.len() as f64;
                db(mean * density * (high - low)) - db(note)
            })
        })
        .collect()
}

/// The regions of the keyboard a recipe takes medians over.
#[derive(Debug, Clone, Copy)]
pub struct Regions<'a> {
    /// The keys the fall is given at, each for the keys less than 6 below
    /// it to 6 above.
    pub falls: &'a [u8],
    /// The keys the noise is averaged over, each region's first and the
    /// next one's first; none where the noise is not compared.
    pub noise: &'a [(u8, u8)],
}

impl Regions<'_> {
    /// Keys every 3 semitones in all of the regions, for [`of_chiff`].
    pub fn keys(&self) -> Vec<u8> {
        let falls = self.falls.iter().map(|&k| (k - 6, k + 6));
        let ranges: Vec<(u8, u8)> = falls.chain(self.noise.iter().copied()).collect();
        (0..=127)
            .step_by(3)
            .filter(|k| ranges.iter().any(|(a, b)| (a..b).contains(&k)))
            .collect()
    }
}

/// What the releases of an instrument are tuned to.
#[derive(Debug, Clone, PartialEq)]
pub struct Tuned {
    /// Milliseconds in which the damped strings fall by 1/e, at each key
    /// of [`Regions::falls`].
    pub falls: Vec<(u8, f64)>,
    /// The noise in each octave of [`OCTAVES`], in dB below the note.
    pub noise: Vec<(f64, f64)>,
}

impl Fields for Tuned {
    /// `fall_ms.<key>` and `noise_db.<lowest Hz of the octave>`, to 0.1.
    fn fields(&self) -> Vec<(String, f64)> {
        let round = |v: f64| (v * 10.0).round() / 10.0;
        let falls = self
            .falls
            .iter()
            .map(|(key, ms)| (format!("fall_ms.{key}"), round(*ms)));
        let noise = self
            .noise
            .iter()
            .map(|(hz, level)| (format!("noise_db.{hz}"), round(*level)));
        falls.chain(noise).collect()
    }
}

impl Tuned {
    /// The medians over `releases`, each with its instrument's name: of
    /// each instrument by region, then over the instruments, so that none
    /// counts for more by having more recordings; the noise then averaged
    /// over the regions. `fall_of` names the instruments whose fall
    /// counts.
    pub fn of<'a>(
        releases: impl IntoIterator<Item = (&'a str, &'a Release)>,
        regions: Regions<'_>,
        fall_of: impl Fn(&str) -> bool,
    ) -> Result<Tuned> {
        let mut instruments: BTreeMap<&str, Vec<&Release>> = BTreeMap::new();
        for (name, release) in releases {
            instruments.entry(name).or_default().push(release);
        }
        let over = |names: &dyn Fn(&str) -> bool, values: &dyn Fn(&Release) -> Vec<f64>| {
            let medians: Vec<f64> = instruments
                .iter()
                .filter(|(name, _)| names(name))
                .filter_map(|(_, rs)| {
                    middle(&rs.iter().flat_map(|r| values(r)).collect::<Vec<_>>())
                })
                .collect();
            middle(&medians)
        };
        let mut falls = Vec::new();
        for &key in regions.falls {
            let near = |r: &Release| {
                if (key - 6..key + 6).contains(&r.key) {
                    r.falls.clone()
                } else {
                    Vec::new()
                }
            };
            match over(&fall_of, &near) {
                Some(seconds) => falls.push((key, 1000.0 * seconds)),
                None => return fail(format!("no partial's fall measured near key {key}")),
            }
        }
        let mut noise = Vec::new();
        for (i, &octave) in OCTAVES.iter().enumerate() {
            if regions.noise.is_empty() {
                break;
            }
            let mut sum = 0.0;
            for &(from, to) in regions.noise {
                let level = |r: &Release| {
                    let within = (from..to).contains(&r.key);
                    let level = r.noise.get(i).copied().flatten().filter(|_| within);
                    level.into_iter().collect()
                };
                match over(&|_| true, &level) {
                    Some(level) => sum += level,
                    None => return fail(format!("no noise measured in {from}..{to} at {octave}")),
                }
            }
            noise.push((octave, sum / regions.noise.len() as f64));
        }
        Ok(Tuned { falls, noise })
    }

    /// [`Self::of`] the recordings in `data`, by their `singer`.
    pub fn of_selection(
        data: &Selection<'_, Release>,
        regions: Regions<'_>,
        fall_of: impl Fn(&str) -> bool,
    ) -> Result<Tuned> {
        let rows = data.items().iter();
        let releases = rows.map(|m| (m.row.singer.as_deref().unwrap_or("-"), &m.value));
        Tuned::of(releases, regions, fall_of)
    }

    /// [`Self::of`] chiff's releases of `instrument`.
    pub fn of_chiff(
        instrument: &Instrument,
        regions: Regions<'_>,
        strings: &Strings,
    ) -> Result<Tuned> {
        let keys = regions.keys();
        let releases = keys
            .iter()
            .map(|&key| of_chiff(instrument, key, strings))
            .collect::<Result<Vec<_>>>()?;
        Tuned::of(releases.iter().map(|r| ("chiff", r)), regions, |_| true)
    }

    /// As tab-separated lines, `field value`.
    pub fn table(&self) -> String {
        let lines = self.fields().into_iter();
        let lines = lines.map(|(field, value)| format!("{field}\t{value}\n"));
        std::iter::once("field\tvalue\n".to_string())
            .chain(lines)
            .collect()
    }
}

/// The columns of [`cells`].
pub fn columns() -> Vec<String> {
    let noise = OCTAVES.iter().map(|hz| format!("noise_db.{hz}"));
    ["key", "partials", "fall_ms"]
        .map(String::from)
        .into_iter()
        .chain(noise)
        .collect()
}

/// A release as cells of a table: its key, how many partials' falls were
/// found, their median in ms, and its noise by octave.
pub fn cells(release: &Release) -> Vec<String> {
    let fall = middle(&release.falls).map_or(String::new(), |s| format!("{:.1}", 1000.0 * s));
    let noise = release.noise.iter();
    let noise = noise.map(|l| l.map_or(String::new(), |l| format!("{l:.1}")));
    [
        release.key.to_string(),
        release.falls.len().to_string(),
        fall,
    ]
    .into_iter()
    .chain(noise)
    .collect()
}

/// The slope of the line through `values`, per value, by least squares;
/// None of fewer than 5.
fn slope(values: &[f64]) -> Option<f64> {
    let n = values.len() as f64;
    let centre = (n - 1.0) / 2.0;
    let sum: f64 = values
        .iter()
        .enumerate()
        .map(|(i, v)| (i as f64 - centre) * v)
        .sum();
    (values.len() >= 5).then(|| sum * 12.0 / (n * (n * n - 1.0)))
}

/// The median, of an even count the mean of the two middle ones.
fn middle(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    (n > 0).then(|| (sorted[(n - 1) / 2] + sorted[n / 2]) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRINGS: Strings = Strings {
        stiffness: |_| 0.0,
        depth: 18.0,
        clear: Clear::OfLoudest(10.0),
    };

    /// Six partials of 220 Hz falling by 1/e in `fall` seconds, over noise
    /// at `noise` of full scale.
    fn falling(fall: f64, noise: f64) -> Audio {
        let rate = 44_100;
        let mut seed = 1u64;
        let samples = (0..rate as usize)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let white = (seed >> 33) as f64 / f64::from(1u32 << 30) - 1.0;
                let tone: f64 = (1..=6)
                    .map(|h| (TAU * 220.0 * f64::from(h) * t).sin())
                    .sum();
                0.1 * tone * (-t / fall).exp() + noise * white
            })
            .collect();
        Audio { samples, rate }
    }

    #[test]
    fn a_known_fall_reads_back() {
        for fall in [0.03, 0.06, 0.13] {
            let found = falls(&falling(fall, 1e-4), 219.0, &STRINGS);
            assert_eq!(found.len(), 6, "{fall}");
            for f in found {
                assert!((f / fall - 1.0).abs() < 0.1, "{fall}: {f}");
            }
        }
    }

    #[test]
    fn known_noise_between_the_partials_reads_back() {
        let held = falling(1e9, 0.0);
        let release = falling(0.05, 0.01);
        // White noise of variance 1/3, over the octave's share of the band,
        // against six sines at 0.1.
        let note = 6.0 * 0.01 / 2.0;
        let levels = noise(&release, 0.3, &held, 220.0, &STRINGS);
        let highs = OCTAVES[1..].iter().chain([&TOP]);
        for ((level, low), high) in levels.iter().zip(OCTAVES).zip(highs).skip(2) {
            let want = db(0.0001 / 3.0 * (high - low) / 22_050.0 / note);
            let level = level.unwrap();
            assert!((level - want).abs() < 2.0, "{low}: {level} {want}");
        }
    }

    #[test]
    fn instruments_count_alike() {
        let release = |key, ms: f64| Release {
            key,
            falls: vec![ms / 1000.0],
            noise: vec![Some(-ms); OCTAVES.len()],
        };
        let all = [
            ("a", release(60, 10.0)),
            ("a", release(61, 10.0)),
            ("a", release(62, 10.0)),
            ("b", release(60, 20.0)),
            ("c", release(60, 30.0)),
            ("c", release(80, 90.0)),
        ];
        let regions = Regions {
            falls: &[60],
            noise: &[(54, 66)],
        };
        let all = || all.iter().map(|(name, r)| (*name, r));
        let tuned = Tuned::of(all(), regions, |_| true).unwrap();
        assert_eq!(tuned.fields()[0], ("fall_ms.60".to_string(), 20.0));
        assert_eq!(tuned.fields()[1], ("noise_db.60".to_string(), -20.0));
        let tuned = Tuned::of(all(), regions, |name| name != "a").unwrap();
        assert_eq!(tuned.fields()[0].1, 25.0);
        let none = Regions {
            falls: &[30],
            noise: &[],
        };
        assert!(Tuned::of(all(), none, |_| true).is_err());
    }
}
