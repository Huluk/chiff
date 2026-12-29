//! How a cellist plays: how a note's level and pitch move, its partials each by
//! itself, what sounds between them, and how the bow turns; on a recorded part
//! and on the same notes played by chiff.

use crate::scales::Bowed;
use crate::track::{STEP, band, deviation, pitch, strength, turns};
use chiff::{Cello, Instrument, Micros, Renderer, Run, Sound, Step};
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::{cents, db, median};
use chiff_tune::{Error, Result};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// The bands compared, in Hz.
pub const BANDS: [(f64, f64); 6] = [
    (1000.0, 1500.0),
    (1500.0, 2200.0),
    (2200.0, 3000.0),
    (3000.0, 4200.0),
    (4200.0, 5600.0),
    (5600.0, 8000.0),
];

/// The bands in which the level between notes a little apart is compared, in Hz.
const APART: [(f64, f64); 2] = [(300.0, 1000.0), (1000.0, 4000.0)];

/// Those in which the scratch of a turning bow is, in Hz.
const SCRATCHED: [(f64, f64); 3] = [(400.0, 1000.0), (1000.0, 2000.0), (2000.0, 5000.0)];

/// Partials are followed every this many seconds.
const HOP: f64 = 0.01;

/// The shortest note measured, and the shortest measured by band, in s.
const SHORTEST: f64 = 0.45;
const HELD: f64 = 0.8;

/// How far a note's pitch swings at the least to be a vibrato, in cents.
const SWUNG: f64 = 8.0;

/// The shortest note whose harmonics are measured, in s.
const LEVELLED: f64 = 0.3;

/// The keys of the open strings, the lowest first.
const OPEN: [f64; 4] = [36.0, 43.0, 50.0, 57.0];

/// A note of a score: when it starts, its pitch in Hz and its length, in s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scored {
    /// In s.
    pub start: f64,
    /// In Hz.
    pub hz: f64,
    /// In s.
    pub length: f64,
}

/// One value a note gives of a thing measured, see [`measure`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Value {
    /// What is measured.
    pub name: String,
    /// The value.
    pub value: f64,
}

/// The notes of `text`, a line each: start, Hz, length.
pub fn scored(text: &str) -> Result<Vec<Scored>> {
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    let note = |line: &str| {
        let cells = line.split_whitespace().map(str::parse);
        match cells
            .collect::<std::result::Result<Vec<f64>, _>>()
            .as_deref()
        {
            Ok(&[start, hz, length]) => Ok(Scored { start, hz, length }),
            _ => Err(Error::new(format!("{line:?}: want start, Hz and length"))),
        }
    };
    lines.map(note).collect()
}

/// The part of `audio` from the first to the last of `notes`, and these from
/// its start on.
pub fn passage(audio: &Audio, notes: &[Scored]) -> Option<(Audio, Vec<Scored>)> {
    let (first, last) = (notes.first()?, notes.last()?);
    let rate = f64::from(audio.rate);
    let end = ((last.start + last.length + 0.4) * rate) as usize;
    let from = (first.start * rate) as usize;
    let samples = audio.samples.get(from..end.min(audio.samples.len()))?;
    let moved = notes.iter().map(|note| Scored {
        start: note.start - first.start,
        ..*note
    });
    let audio = Audio {
        samples: samples.to_vec(),
        rate: audio.rate,
    };
    Some((audio, moved.collect()))
}

/// `notes` played by chiff in one run, each up to the next where it starts
/// within 50 ms.
pub fn played(notes: &[Scored]) -> Result<Audio> {
    const RATE: u32 = 48_000;
    let failed = |e: chiff::Error| Error::new(format!("the passage: {e}"));
    let micros = |s: f64| Micros((s * 1e6).round() as i64);
    let mut at = Micros(0);
    let mut steps = Vec::new();
    for (i, note) in notes.iter().enumerate() {
        let start = micros(note.start);
        if start > at {
            steps.push(Step::Rest(Micros(start.0 - at.0)));
            at = start;
        }
        let end = note.start + note.length;
        let end = match notes.get(i + 1) {
            Some(next) if next.start - end < 0.05 => next.start,
            _ => end,
        };
        let length = Micros(micros(end).0 - at.0);
        steps.push(Step::note(note.hz, length));
        at = micros(end);
    }
    let run = Run::new(Instrument::Cello(Cello::default()), steps).seed(1);
    let mut renderer = Renderer::new(RATE).map_err(failed)?;
    let played = renderer.render(&Sound::Run(run)).map_err(failed)?;
    // From the time of the first note on, as the recording.
    let samples = &played.samples[played.lead_in..];
    Ok(Audio {
        samples: samples.iter().map(|&s| f64::from(s)).collect(),
        rate: RATE,
    })
}

/// The power of each partial of a note, and between each and the next, every
/// [`HOP`].
struct Partials {
    hz: f64,
    /// How far the pitch lies from the note's, in cents, every [`HOP`].
    cents: Vec<f64>,
    own: Vec<Vec<f64>>,
    between: Vec<Vec<f64>>,
    /// The middle of the first moment, in s.
    from: f64,
}

/// `note`, at about `hz`, followed along its turns; none where its pitch is
/// unclear.
fn partials(note: &Audio, hz: f64) -> Option<Partials> {
    let rate = f64::from(note.rate);
    let heard = pitch(note, hz * 0.9, hz * 1.11);
    if heard.clarity(0.8) < 0.8 {
        return None;
    }
    let pitches = heard.at_samples(0.7, note.samples.len(), note.rate);
    let turns = turns(&pitches, note.rate);
    let size = (rate * f64::max(0.03, 5.0 / hz)) as usize;
    let hop = (rate * HOP) as usize;
    let window: Vec<f64> = (0..size)
        .map(|i| (1.0 - (TAU * i as f64 / size as f64).cos()) / size as f64)
        .collect();
    let count = (9000.0 / hz) as usize;
    let moments = note.samples.len().checked_sub(size)? / hop;
    let (mut own, mut between) = (vec![Vec::new(); count], vec![Vec::new(); count]);
    // What a Hann window hears of a noise, against all of it up to the next
    // partial.
    let share = hz / (1.5 * rate / size as f64);
    for m in 0..moments {
        let at = m * hop..m * hop + size;
        let samples = note.samples[at.clone()].iter().zip(&window);
        let mut moving: Vec<Complex<f64>> =
            samples.map(|(x, w)| Complex::new(x * w, 0.0)).collect();
        let half: Vec<Complex<f64>> = turns[at]
            .iter()
            .map(|turns| Complex::cis(-0.5 * TAU * turns))
            .collect();
        let mut next = || {
            let mut sum = Complex::new(0.0, 0.0);
            for (value, turn) in moving.iter_mut().zip(&half) {
                *value *= turn;
                sum += *value;
            }
            2.0 * sum.norm_sqr()
        };
        next();
        for n in 0..count {
            own[n].push(next());
            between[n].push(next() * share);
        }
    }
    let middle = |m: usize| cents(pitches[m * hop + size / 2], hz);
    Some(Partials {
        hz,
        cents: (0..moments).map(middle).collect(),
        own,
        between,
        from: size as f64 / rate / 2.0,
    })
}

/// How strong the harmonics are of each of `notes` in `audio` that lasts long
/// enough, less what sounds between them.
pub fn levels(audio: &Audio, notes: &[Scored]) -> Vec<Bowed> {
    let rate = f64::from(audio.rate);
    let at = |s: f64| ((s * rate) as usize).min(audio.samples.len());
    let long = notes.iter().filter(|note| note.length >= LEVELLED);
    let bowed = long.filter_map(|note| {
        let held = at(note.start + 0.1)..at(note.start + note.length - 0.05);
        let part = Audio {
            samples: audio.samples[held].to_vec(),
            rate: audio.rate,
        };
        let heard = partials(&part, note.hz)?;
        let mean = |of: &[f64]| of.iter().sum::<f64>() / of.len().max(1) as f64;
        let levels = heard.own.iter().zip(&heard.between);
        let levels = levels.map(|(own, between)| db((mean(own) - mean(between)).max(1e-15)));
        let key = 69.0 + 12.0 * (note.hz / 440.0).log2();
        Some(Bowed {
            loud: false,
            string: OPEN
                .iter()
                .rposition(|&open| key >= open - 0.5)
                .unwrap_or(0),
            hz: note.hz,
            levels: levels.collect(),
        })
    });
    bowed.collect()
}

/// How sharp the pulse in each period of `note` is between `low` and `high` Hz:
/// its highest against its RMS, the median over the periods from 0.3 s on up
/// to 0.2 s before the end.
fn pulse(note: &Audio, hz: f64, (low, high): (f64, f64)) -> Option<f64> {
    let rate = f64::from(note.rate);
    let strong = strength(&note.samples, rate, low, high, 4);
    let end = strong.len().checked_sub((0.2 * rate) as usize)?;
    let middle = strong.get((0.3 * rate) as usize..end)?;
    let sharp = middle.chunks_exact((rate / hz) as usize).map(|period| {
        let power = period.iter().map(|x| x * x).sum::<f64>() / period.len() as f64;
        period.iter().copied().fold(0.0, f64::max) / power.sqrt()
    });
    median(&sharp.collect::<Vec<f64>>())
}

/// How uneven the swings `x` are, one after another: how far the time each takes
/// strays, and how far its width, as shares of their means; none of fewer than
/// three.
fn uneven(x: &[f64]) -> (f64, f64) {
    let rises = (1..x.len()).filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0);
    let rises: Vec<(usize, f64)> = rises
        .map(|i| (i, i as f64 - x[i] / (x[i] - x[i - 1])))
        .collect();
    if rises.len() < 4 {
        return (f64::NAN, f64::NAN);
    }
    let times: Vec<f64> = rises.windows(2).map(|w| w[1].1 - w[0].1).collect();
    let widths = rises.windows(2).map(|w| {
        let swing = &x[w[0].0..w[1].0];
        let most = swing.iter().copied().fold(f64::MIN, f64::max);
        most - swing.iter().copied().fold(f64::MAX, f64::min)
    });
    let share = |of: &[f64]| deviation(of) / (of.iter().sum::<f64>() / of.len() as f64);
    (share(&times), share(&widths.collect::<Vec<f64>>()))
}

/// How strong the noise between the partials is from `low` to `high` Hz as the bow
/// turns around `turn`, at its loudest, in dB beside the notes there.
fn scratch(audio: &Audio, turn: f64, (low, high): (f64, f64)) -> f64 {
    const SIZE: usize = 4096;
    let rate = f64::from(audio.rate);
    let plan = FftPlanner::new().plan_fft_forward(SIZE);
    let at = |hz: f64| (hz * SIZE as f64 / rate) as usize;
    let window = |i: usize| 0.5 - 0.5 * (TAU * i as f64 / SIZE as f64).cos();
    // The weakest quarter of the band's frequencies lies between the partials.
    let noise = |middle: f64| {
        let from = ((middle * rate) as usize).checked_sub(SIZE / 2)?;
        let samples = audio.samples.get(from..from + SIZE)?;
        let samples = samples.iter().enumerate();
        let mut turned: Vec<Complex<f64>> = samples
            .map(|(i, x)| Complex::new(x * window(i), 0.0))
            .collect();
        plan.process(&mut turned);
        let mut powers: Vec<f64> = turned[at(low)..at(high)]
            .iter()
            .map(Complex::norm_sqr)
            .collect();
        powers.sort_by(f64::total_cmp);
        powers.get(powers.len() / 4).copied()
    };
    let moments = (0..=12).filter_map(|k| noise(turn - 0.06 + 0.01 * f64::from(k)));
    let loudest = moments.fold(0.0, f64::max);
    let from = ((turn - 0.4).max(0.0) * rate) as usize;
    let to = (((turn + 0.4) * rate) as usize).min(audio.samples.len());
    let around = &audio.samples[from.min(to)..to];
    let power = around.iter().map(|x| x * x).sum::<f64>() / around.len() as f64;
    db(loudest / (power * SIZE as f64))
}

/// The strength of `note` in each fifth of its length, in dB, and where in it, in
/// ms, it is strongest; none for one too short to tell.
fn fifths(audio: &Audio, note: &Scored) -> Option<([f64; 5], f64)> {
    let rate = f64::from(audio.rate);
    let every = (0.005 * rate) as usize;
    let from = (note.start.max(0.0) * rate) as usize;
    let to = ((note.start + note.length) * rate) as usize;
    let samples = audio.samples.get(from..to.min(audio.samples.len()))?;
    let power = |x: &[f64]| x.iter().map(|x| x * x).sum::<f64>() / x.len() as f64;
    if samples.len() < 40 * every {
        return None;
    }
    // Over 25 ms, some periods of the lowest notes.
    let strong = samples.windows(5 * every).step_by(every).map(power);
    let strong: Vec<f64> = strong.collect();
    let most = (0..strong.len()).max_by(|&a, &b| strong[a].total_cmp(&strong[b]))?;
    let fifth = samples.len() / 5;
    let of = |k: usize| db(power(&samples[k * fifth..(k + 1) * fifth]) + 1e-14);
    Some((std::array::from_fn(of), 5.0 * most as f64 + 12.5))
}

/// How detached `notes` of 0.25 to 1 s fade: by how many dB from their strongest
/// fifth to their last (`fades`), and after how many ms they are strongest
/// (`fullest`).
pub fn fades(audio: &Audio, notes: &[Scored]) -> Vec<Value> {
    let short = notes.iter().filter(|n| (0.25..=1.0).contains(&n.length));
    let heard = short.filter_map(|note| fifths(audio, note));
    let values = heard.flat_map(|(fifths, fullest)| {
        let most = fifths.iter().copied().fold(f64::MIN, f64::max);
        let value = |name: &str, value| Value {
            name: name.into(),
            value,
        };
        [value("fades", most - fifths[4]), value("fullest", fullest)]
    });
    values.collect()
}

/// What is measured on `notes`, played in `audio`, a value per note:
///
/// - `sways`: how far the pitch swings either way between 4 and 8.5 Hz, in
///   cents; on notes of 0.8 s and more that swing by over 8 cents, how uneven
///   that is from swing to swing: `pace` and `width`, as shares;
/// - `wanders`: how far the level moves slower than 3 Hz, in dB, and `wobbles`:
///   how far each partial's between 3 and 9 Hz, `trembles`: how far the level
///   faster than 9 Hz;
/// - `grows`: how much stronger the last fifth of a note of 0.25 to 1.2 s is than
///   its first, in dB;
/// - `turns`: how far the level dips where a bow turns, in dB; `between_notes`:
///   how far it falls, by band, in the middle between notes 50 to 250 ms
///   apart; `scratch`: how strong the noise between the partials is where a bow
///   turns, by band;
///
/// and by band, on notes of 0.8 s and more, `level`: how strong, beside the
/// partials below 1 kHz, in dB; `alone`: how far each partial moves by itself
/// between 2 and 30 Hz, in dB; `pulse`: how sharp the pulse in each period is;
/// and `between`: what sounds between the partials, as `level`.
pub fn measure(audio: &Audio, notes: &[Scored]) -> Vec<Value> {
    let rate = f64::from(audio.rate);
    let mut values = Vec::new();
    let mut add = |name: String, value: f64| {
        if value.is_finite() {
            values.push(Value { name, value });
        }
    };
    let at = |s: f64| ((s.max(0.0) * rate) as usize).min(audio.samples.len());
    for note in notes.iter().filter(|note| note.length >= SHORTEST) {
        let samples = audio.samples[at(note.start)..at(note.start + note.length)].to_vec();
        let part = Audio {
            samples,
            rate: audio.rate,
        };
        let Some(heard) = partials(&part, note.hz) else {
            continue;
        };
        let moments = heard.cents.len();
        let within = |from: f64, to: f64| {
            let first = ((from - heard.from) / HOP).max(0.0).ceil() as usize;
            let last = ((note.length - to - heard.from) / HOP).max(0.0) as usize;
            first.min(moments)..last.min(moments)
        };
        let middle = within(0.12, 0.12);
        if middle.len() < 20 {
            continue;
        }
        let sum = |of: &[Vec<f64>], m: usize| of.iter().map(|p| p[m]).sum::<f64>();
        let of_band = |of: &[Vec<f64>], (low, high): (f64, f64)| -> Vec<Vec<f64>> {
            let mut n = 0.0;
            let own = of.iter().filter(|_| {
                n += 1.0;
                (low..high).contains(&(n * heard.hz))
            });
            own.cloned().collect()
        };
        let sways = band(&heard.cents[middle.clone()], 1.0 / HOP, 4.0, 8.5, 2);
        let swings = std::f64::consts::SQRT_2 * deviation(&sways);
        add("sways".into(), swings);
        if note.length >= HELD && swings > SWUNG {
            let (pace, width) = uneven(&sways);
            add("pace".into(), pace);
            add("width".into(), width);
        }
        let whole: Vec<f64> = middle.clone().map(|m| db(sum(&heard.own, m))).collect();
        add(
            "wanders".into(),
            deviation(&band(&whole, 1.0 / HOP, 0.0, 3.0, 2)),
        );
        let trembles = band(&whole, 1.0 / HOP, 9.0, 40.0, 2);
        add("trembles".into(), deviation(&trembles));
        let levels = heard.own.iter().map(|p| -> Vec<f64> {
            let levels = p[middle.clone()].iter();
            levels.map(|&power| db(power + 1e-15)).collect()
        });
        let levels: Vec<Vec<f64>> = levels.collect();
        let mean = |x: &[f64]| x.iter().sum::<f64>() / x.len() as f64;
        let most = levels.iter().map(|x| mean(x)).fold(f64::MIN, f64::max);
        let heard_well = levels.iter().filter(|x| mean(x) > most - 35.0).take(15);
        let wobbles = heard_well.map(|x| deviation(&band(x, 1.0 / HOP, 3.0, 9.0, 2)));
        if let Some(wobbles) = median(&wobbles.collect::<Vec<f64>>()) {
            add("wobbles".into(), wobbles);
        }
        let middle = within(0.3, 0.2);
        if note.length < HELD || middle.len() < 25 {
            continue;
        }
        let power = |of: &[Vec<f64>]| middle.clone().map(|m| sum(of, m)).sum::<f64>();
        let low = power(&of_band(&heard.own, (0.0, 1000.0)));
        for (low_hz, high_hz) in BANDS {
            let own = of_band(&heard.own, (low_hz, high_hz));
            let name = |what: &str| format!("{what}.{low_hz}");
            add(name("level"), db(power(&own) / low));
            let between = of_band(&heard.between, (low_hz, high_hz));
            add(name("between"), db(power(&between) / low));
            let levels = own.iter().map(|p| -> Vec<f64> {
                let levels = p[middle.clone()].iter();
                levels.map(|&power| db(power + 1e-15)).collect()
            });
            let levels: Vec<Vec<f64>> = levels.collect();
            let together: Vec<f64> = (0..middle.len()).map(|m| sum(&levels, m)).collect();
            let count = levels.len() as f64;
            let alone = levels.iter().map(|x| {
                let own = x.iter().zip(&together);
                let own: Vec<f64> = own.map(|(x, all)| x - all / count).collect();
                deviation(&band(&own, 1.0 / HOP, 2.0, 30.0, 2))
            });
            if levels.len() > 1 {
                let alone = median(&alone.collect::<Vec<f64>>());
                add(name("alone"), alone.unwrap_or(f64::NAN));
            }
            if let Some(pulse) = pulse(&part, heard.hz, (low_hz, high_hz)) {
                add(name("pulse"), pulse);
            }
        }
    }
    for note in notes.iter().filter(|n| (0.25..=1.2).contains(&n.length)) {
        if let Some((fifths, _)) = fifths(audio, note) {
            add("grows".into(), fifths[4] - fifths[0]);
        }
    }
    let hop = (rate * STEP) as usize;
    let power = |x: &[f64]| db(x.iter().map(|x| x * x).sum::<f64>() / hop as f64 + 1e-14);
    let levels: Vec<f64> = audio.samples.chunks_exact(hop).map(power).collect();
    for pair in notes.windows(2) {
        let (one, next) = (&pair[0], &pair[1]);
        let close = (one.start + one.length - next.start).abs() < 0.03;
        let at = (next.start / STEP) as usize;
        if close && at >= 30 && at + 40 <= levels.len() {
            let around = median(&levels[at - 30..at + 40]).unwrap_or(f64::NAN);
            let least = levels[at - 20..at + 20].iter().copied();
            add("turns".into(), around - least.fold(f64::INFINITY, f64::min));
        }
    }
    for pair in notes.windows(2) {
        let (one, next) = (&pair[0], &pair[1]);
        let close = (one.start + one.length - next.start).abs() < 0.03;
        if close && one.length >= 0.35 && next.length >= 0.35 {
            for band in SCRATCHED {
                let scratch = scratch(audio, next.start, band);
                add(format!("scratch.{}", band.0), scratch);
            }
        }
    }
    for (low, high) in APART {
        let own = band(&audio.samples, rate, low, high, 3);
        let power = |from: f64, to: f64| {
            let own = &own[at(from)..at(to)];
            db(own.iter().map(|x| x * x).sum::<f64>() / own.len().max(1) as f64 + 1e-14)
        };
        for pair in notes.windows(2) {
            let (end, next) = (pair[0].start + pair[0].length, pair[1].start);
            if (0.05..0.25).contains(&(next - end)) && pair[0].length >= 0.3 {
                let middle = (end + next) / 2.0;
                let falls = power(end - 0.2, end - 0.1) - power(middle - 0.02, middle + 0.04);
                add(format!("between_notes.{low}"), falls);
            }
        }
    }
    values
}

/// What [`measure`] and [`fades`] measure, by name, in order.
pub fn names() -> Vec<String> {
    let whole = [
        "sways", "pace", "width", "wanders", "trembles", "wobbles", "grows", "turns", "fades",
        "fullest",
    ]
    .map(String::from);
    let apart = APART.map(|(low, _)| format!("between_notes.{low}"));
    let by_band = ["level", "alone", "pulse", "between"].into_iter();
    let by_band = by_band.flat_map(|what| BANDS.map(|(low, _)| format!("{what}.{low}")));
    let scratched = SCRATCHED.map(|(low, _)| format!("scratch.{low}"));
    let whole = whole.into_iter().chain(apart).chain(scratched);
    whole.chain(by_band).collect()
}

/// The median over all notes of each of [`names`].
pub fn medians<'a>(values: impl Iterator<Item = &'a Value> + Clone) -> Vec<(String, f64)> {
    let of = |name: String| {
        let own = values.clone().filter(|v| v.name == name);
        let middle = median(&own.map(|v| v.value).collect::<Vec<f64>>());
        (name, middle.unwrap_or(f64::NAN))
    };
    names().into_iter().map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A note whose pitch swings by 20 cents and whose level by 3 dB, over a
    /// little noise.
    #[test]
    fn measures_a_note() {
        let rate = 44_100;
        let time = |i: usize| i as f64 / 44_100.0;
        let hz = |i: usize| 200.0 * (20.0 / 1200.0 * (TAU * 6.0 * time(i)).sin()).exp2();
        let pitches: Vec<f64> = (0..132_300).map(hz).collect();
        let turns = turns(&pitches, rate);
        let samples = turns.iter().enumerate().map(|(i, turns)| {
            let level = 10f64.powf(3.0 * (TAU * time(i)).sin() / 20.0);
            let wave: f64 = (1..40)
                .map(|n| (TAU * f64::from(n) * turns).sin() / f64::from(n))
                .sum();
            0.1 * level * wave
        });
        let audio = Audio {
            samples: samples.collect(),
            rate,
        };
        let note = Scored {
            start: 0.0,
            hz: 200.0,
            length: 3.0,
        };
        let values = medians(measure(&audio, &[note]).iter());
        let of = |name: &str| values.iter().find(|v| v.0 == name).unwrap().1;
        assert!((of("sways") - 20.0).abs() < 2.5, "{}", of("sways"));
        assert!(of("pace") < 0.03, "{}", of("pace"));
        assert!(of("width") < 0.1, "{}", of("width"));
        assert!(of("trembles") < 0.3, "{}", of("trembles"));
        assert!((of("wanders") - 2.1).abs() < 0.4, "{}", of("wanders"));
        assert!(of("wobbles") < 0.3, "{}", of("wobbles"));
        assert!(of("alone.2200") < 0.3, "{}", of("alone.2200"));
        assert!(of("between.1500") < -45.0, "{}", of("between.1500"));
        assert!(
            (-16.7..-14.7).contains(&of("level.1500")),
            "{}",
            of("level.1500")
        );
    }

    #[test]
    fn chiff_plays_a_passage() {
        let notes = scored("1.0\t146.8\t0.5\n1.52\t196\t1.0\n3.0\t98\t0.5\n").unwrap();
        let audio = Audio {
            samples: vec![0.1; 200_000],
            rate: 44_100,
        };
        let (cut, notes) = passage(&audio, &notes).unwrap();
        assert_eq!(cut.samples.len(), (2.9 * 44_100.0) as usize);
        assert_eq!(notes[1].start, 0.52);
        let played = played(&notes).unwrap();
        assert_eq!(played.samples.len(), 48_000 * 31 / 10);
        assert!(scored("1 2").is_err());
    }
}
