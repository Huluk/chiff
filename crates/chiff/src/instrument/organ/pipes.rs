//! How the organ's pipes speak: the flue pipes' speech and chiff, the
//! reeds' onset, flicker, noise and sound between the harmonics.

use core::f64::consts::{LN_10, PI};

use super::data::{FlueVoice, ReedOnsetRow};
use crate::math::{self, note_of};
use crate::random::{Random, seed_for};
use crate::signal::{from_db, rms_of};
use crate::synth::curve::{curve_at, value_at};
use crate::synth::filters::{Biquad, butterworth, filter_all_in_place, filter_in_place, resonator};
use crate::synth::{rise, steady_noise, white_noise};
use crate::time::{Micros, samples_for};

/// How far each reed wavers in level, all its partials alike: by up to
/// ±2.5 %, heading somewhere new about [`WAVER_RATE`] times a second. A flue
/// pipe's partials drift at that rate each on its own, as far as its voice has it.
pub(super) const WAVER_DEPTH: f64 = 0.025;
pub(super) const WAVER_RATE: f64 = 5.0;

/// The RMS of [`crate::synth::additive::smooth_noise`].
const SMOOTH_RMS: f64 = 0.5;

/// Where the wind of a flue pipe begins and ends, by the pipe's pitch.
const WIND_LOW: f64 = 0.6;
const WIND_HIGH: f64 = 8.0;

/// How much of its measured swell, in dB, each partial of a reed has as it
/// starts to speak: a milder start than the recordings'.
const REED_SWELL: f64 = 0.5;

/// How far under its measured level, in dB, a reed sounds between its
/// harmonics as it starts to speak: milder than the recordings.
const REED_BETWEEN: f64 = -6.0;

/// How far under the harmonics, in dB, a reed may sound between them at
/// least; softer, it is left out.
const BETWEEN_FLOOR: f64 = -40.0;

/// How much of its measured flicker a reed has: less, as the flicker
/// measured is in part the recordings' noise.
const REED_FLICKER: f64 = 2.0 / 3.0;

/// The band of a reed's flicker in Hz.
pub(super) const FLICKER_LOW: f64 = 2.0;
pub(super) const FLICKER_HIGH: f64 = 20.0;

/// The edges in Hz of the bands of a reed's noise, the last up to Nyquist.
pub(super) const NOISE_EDGES: [f64; 5] = [2000.0, 4000.0, 6000.0, 8000.0, 10000.0];

/// How fast the puff of a chiff falls, as a time constant in seconds.
const PUFF_FALL: f64 = 0.015;

/// Over how long the puff of a chiff averages to its measured puff, in
/// seconds.
const PUFF_SPAN: f64 = 0.03;

/// The level of a pipe's chiff, in dB against its steady tone.
pub(super) const CHIFF_LEVEL: f64 = -58.0;

/// How a partial rises against its steady level, by the seconds into the
/// note.
#[derive(Clone, Copy)]
pub(super) enum Gain {
    /// A raised cosine over this many seconds.
    Flue(f64),
    Reed(ReedGroup),
}

/// A group of a reed's partials: rising as a raised cosine over `span`
/// seconds from `from`, swelling by `over` up to `top` and back by
/// `end`.
#[derive(Clone, Copy)]
pub(super) struct ReedGroup {
    from: f64,
    span: f64,
    over: f64,
    top: f64,
    end: f64,
}

impl Gain {
    pub(super) fn at(self, seconds: f64) -> f64 {
        match self {
            Gain::Flue(span) => rise(math::min(1.0, seconds / span)),
            Gain::Reed(ReedGroup {
                from,
                span,
                over,
                top,
                end,
            }) => {
                if seconds <= from {
                    return 0.0;
                }
                let up = math::min(1.0, (seconds - from) / span);
                let bump = if seconds < top {
                    (seconds - from) / (top - from)
                } else {
                    math::max(0.0, 1.0 - (seconds - top) / (end - top))
                };
                rise(up) * (1.0 + (over - 1.0) * rise(bump))
            }
        }
    }
}

/// `rows` at the MIDI `note`, interpolated between them and held beyond.
pub(super) fn rows_at(rows: &[(i32, &[f64])], note: f64) -> Vec<f64> {
    let (first, last) = (rows[0], rows[rows.len() - 1]);
    if note <= f64::from(first.0) {
        return first.1.to_vec();
    }
    if note >= f64::from(last.0) {
        return last.1.to_vec();
    }
    let mut i = 1;
    while f64::from(rows[i].0) < note {
        i += 1;
    }
    let (a, b) = (rows[i - 1], rows[i]);
    let t = (note - f64::from(a.0)) / f64::from(b.0 - a.0);
    a.1.iter()
        .zip(b.1)
        .map(|(&from, &to)| from + t * (to - from))
        .collect()
}

/// How partial n (from 0) of `voice` at `hz` rises: as a raised cosine
/// over its fade, the first over its broad fade (at least 10 ms), partial
/// n over its lead times that.
pub(super) fn flue_speech(voice: &FlueVoice, hz: f64) -> impl Fn(usize) -> Gain {
    let fade = math::max(10.0, curve_at(voice.broad, hz)) / 1000.0;
    let leads = rows_at(voice.leads, note_of(hz));
    move |n| {
        Gain::Flue(if n == 0 {
            fade
        } else {
            fade * leads[(n - 1).min(leads.len() - 1)]
        })
    }
}

/// How far partial n (from 0) of `voice` at `hz` drifts, in dB where its
/// course is at 1.
pub(super) fn drift_of(voice: &FlueVoice, hz: f64) -> impl Fn(usize) -> f64 + use<> {
    let drift = rows_at(voice.drift, note_of(hz));
    move |n| drift[n.min(drift.len() - 1)] / SMOOTH_RMS
}

/// The wind of a flue pipe: its pitch, the mean square of its wind from one
/// harmonic to the next, and how it speaks.
pub(super) struct Wind {
    hz: f64,
    power: f64,
    gain: Gain,
}

/// The wind of a pipe of `voice` at `hz`, its steady tone of `power` as mean
/// square, rising with its first partial's `gain`.
pub(super) fn wind_at(voice: &FlueVoice, hz: f64, power: f64, gain: Gain) -> Wind {
    let share = from_db(value_at(voice.wind, note_of(hz))).powi(2);
    Wind {
        hz,
        power: share * power,
        gain,
    }
}

/// The wind of the pipes `winds`, `length` samples at `rate`: one noise for
/// all, drawn from `seed`, from [`WIND_LOW`] times the lowest one's pitch to
/// [`WIND_HIGH`] times their mean pitch, the louder ones counting more; its
/// level taken every `step` samples. None where silent.
pub(super) fn wind_of(
    winds: &[Wind],
    length: usize,
    step: usize,
    rate: u32,
    seed: i64,
) -> Option<Vec<f64>> {
    let total: f64 = winds.iter().map(|wind| wind.power).sum();
    if total == 0.0 {
        return None;
    }
    let lowest = winds.iter().fold(f64::INFINITY, |l, w| math::min(l, w.hz));
    let mean = winds.iter().map(|w| w.power * w.hz.ln()).sum::<f64>() / total;
    let pitch = mean.exp();
    let half = f64::from(rate) / 2.0;
    let mut filters = vec![butterworth(WIND_LOW * lowest, rate, true)];
    if WIND_HIGH * pitch < 0.9 * half {
        filters.push(butterworth(WIND_HIGH * pitch, rate, false));
    }
    let mut noise = steady_noise(length, seed);
    filter_all_in_place(&filters, &mut noise);
    // The noise has a mean square of a third, spread evenly up to `half`.
    let scale = (3.0 * half / pitch).sqrt();
    let level_at = |j: usize| {
        let seconds = (j * step) as f64 / f64::from(rate);
        let power = |wind: &Wind| wind.power * wind.gain.at(seconds).powi(2);
        scale * winds.iter().map(power).sum::<f64>().sqrt()
    };
    let mut from = level_at(0);
    for (j, noise) in noise.chunks_mut(step).enumerate() {
        let to = level_at(j + 1);
        let slope = (to - from) / step as f64;
        for (i, value) in noise.iter_mut().enumerate() {
            *value *= from + slope * i as f64;
        }
        from = to;
    }
    Some(noise)
}

/// A reed's onset at a note, see [`ReedOnsetRow`].
pub(super) struct Onset {
    start: Vec<f64>,
    rise: Vec<f64>,
    peak: Vec<f64>,
    swell: Vec<f64>,
    settle: f64,
    between: f64,
    fall: f64,
}

/// `rows` at the MIDI `note`, interpolated between them and held beyond.
pub(super) fn onset_at(rows: &[ReedOnsetRow], note: f64) -> Onset {
    let mut i = 0;
    while i < rows.len() - 1 && f64::from(rows[i].note) < note {
        i += 1;
    }
    let (a, b) = (&rows[i.saturating_sub(1)], &rows[i]);
    let t = if i == 0 {
        0.0
    } else {
        ((note - f64::from(a.note)) / f64::from(b.note - a.note)).clamp(0.0, 1.0)
    };
    let mix = |from: f64, to: f64| from + t * (to - from);
    let mixed = |from: &[f64], to: &[f64]| -> Vec<f64> {
        from.iter().zip(to).map(|(&f, &t)| mix(f, t)).collect()
    };
    Onset {
        start: mixed(a.start, b.start),
        rise: mixed(a.rise, b.rise),
        peak: mixed(a.peak, b.peak),
        swell: mixed(a.swell, b.swell),
        settle: mix(a.settle, b.settle),
        between: mix(a.between, b.between),
        fall: mix(a.fall, b.fall),
    }
}

/// The share of a raised cosine's span before it reaches 10 %.
fn tenth() -> f64 {
    0.8f64.acos() / PI
}

/// How partial n (from 0) of a reed rises with `onset`: its group's rise,
/// from where partial 1 starts, and its swell, [`REED_SWELL`] of the
/// measured in dB, peaking at its time and gone at the settling time, or
/// 50 ms after the peak, both counted, as the starts, from where partial
/// 1 reaches 10 %. Partial 2 starts no sooner and swells no more than
/// partial 1.
pub(super) fn reed_speech(onset: &Onset) -> impl Fn(usize) -> Gain + use<> {
    let (start, swell) = (&onset.start, &onset.swell);
    let share = tenth();
    let span = |g: usize| onset.rise[g] / (1.0 - 2.0 * share) / 1000.0;
    let origin = |g: usize| {
        (if g == 1 {
            math::max(start[0], start[1])
        } else {
            start[g]
        }) / 1000.0
            - share * span(g)
    };
    let tenth = -origin(0);
    let groups: Vec<ReedGroup> = (0..start.len())
        .map(|g| {
            let from = math::max(0.0, origin(g) - origin(0));
            let over = from_db(
                REED_SWELL
                    * if g == 1 {
                        math::min(swell[0], swell[1])
                    } else {
                        swell[g]
                    },
            );
            let top = math::max(onset.peak[g] / 1000.0 + tenth, from + span(g) / 2.0);
            let end = math::max(onset.settle / 1000.0 + tenth, top + 0.05);
            ReedGroup {
                from,
                span: span(g),
                over,
                top,
                end,
            }
        })
        .collect();
    move |n| {
        Gain::Reed(
            groups[match n {
                0 => 0,
                1 => 1,
                2 | 3 => 2,
                4..8 => 3,
                _ => 4,
            }],
        )
    }
}

/// The sound of a reed between its harmonics of `amplitudes` at `hz` as
/// it starts to speak with `onset`, at most `length` samples at `rate`:
/// partials half-way between harmonics 1 to 17, each its onset's between
/// dB and [`REED_BETWEEN`] under its neighbours' geometric mean, rising
/// with partial 1's gain `first` up to its steady level and falling with
/// its onset's fall, as long as they lie within 60 dB of that; none under
/// [`BETWEEN_FLOOR`]. Partial k + ½ starts at k + ½ times `phase`.
pub(super) fn between_harmonics(
    onset: &Onset,
    amplitudes: &[f64],
    hz: f64,
    phase: f64,
    first: Gain,
    length: usize,
    rate: u32,
) -> Option<Vec<f64>> {
    let level = onset.between + REED_BETWEEN;
    if level < BETWEEN_FLOOR {
        return None;
    }
    let rate_hz = f64::from(rate);
    let fall = onset.fall / 1000.0;
    let count = length.min((fall * 1000f64.ln() * rate_hz).ceil() as usize);
    let gains: Vec<f64> = (0..count)
        .map(|i| {
            let at = i as f64;
            math::min(1.0, first.at(at / rate_hz)) * (-at / rate_hz / fall).exp()
        })
        .collect();
    let mut sound = vec![0.0; count];
    for k in 1..amplitudes.len().min(17) {
        let ratio = k as f64 + 0.5;
        let amplitude = (amplitudes[k - 1] * amplitudes[k]).sqrt();
        if ratio * hz >= rate_hz / 2.0 || amplitude == 0.0 {
            continue;
        }
        let turn = 2.0 * PI * ratio * hz / rate_hz;
        let (along, across) = (turn.cos(), turn.sin());
        let (mut c, mut s) = ((ratio * phase).cos(), (ratio * phase).sin());
        let scale = amplitude * from_db(level);
        for (value, &gain) in sound.iter_mut().zip(&gains) {
            *value += scale * gain * s;
            (c, s) = (c * along - s * across, s * along + c * across);
        }
    }
    Some(sound)
}

/// How much partial n (from 0) of a reed with `flicker` at the MIDI
/// `note` flickers, as a fraction of its level RMS and as many radians:
/// from the 9th, [`REED_FLICKER`] of its group's, never less than a lower
/// group's.
pub(super) fn flicker_at(flicker: &[(i32, &[f64])], note: f64) -> impl Fn(usize) -> f64 + use<> {
    let mut most = 0.0;
    let depths: Vec<f64> = rows_at(flicker, note)
        .into_iter()
        .map(|db| {
            most = math::max(most, db);
            REED_FLICKER * most * LN_10 / 20.0
        })
        .collect();
    move |n| match n {
        0..8 => 0.0,
        8..16 => depths[0],
        16..32 => depths[1],
        32..64 => depths[2],
        _ => depths[3],
    }
}

/// `levels`, one a semitone from MIDI 36, at the MIDI `note`,
/// interpolated between them and held beyond.
pub(super) fn reed_level_at(levels: &[f64], note: f64) -> f64 {
    let at = (note - 36.0).clamp(0.0, levels.len() as f64 - 1.0);
    let i = at.floor() as usize;
    if i == levels.len() - 1 {
        return levels[i];
    }
    levels[i] + (at - i as f64) * (levels[i + 1] - levels[i])
}

/// The phase partial n (from 0) of a reed starts at against its harmonic,
/// the same at every note, so that its partials do not add up to a pulse
/// each period.
pub(super) fn scattered(n: usize) -> f64 {
    if n == 0 {
        return 0.0;
    }
    2.0 * PI * Random::new(7919 * n as i64 + 1).next_double()
}

/// The band of [`NOISE_EDGES`] a partial at `hz` from 2 kHz lies in.
pub(super) fn noise_band(hz: f64) -> usize {
    NOISE_EDGES
        .iter()
        .rposition(|&edge| edge <= hz)
        .expect("from 2 kHz")
}

/// The share of a reed's partial at `hz` that sounds as noise, as
/// `shares` has it by band from 2 kHz.
pub(super) fn share_at(shares: &[f64], hz: f64) -> f64 {
    if hz < NOISE_EDGES[0] {
        0.0
    } else {
        shares[(shares.len() - 1).min(noise_band(hz))]
    }
}

/// How much of a reed's noise its power is measured over.
const NOISE_MEASURED: Micros = Micros(500_000);

/// The noise of reed `ranks`, each of its power in each band of
/// [`NOISE_EDGES`] as mean square, rising with its gain, at most
/// `length` samples at `rate`: each band its own noise, drawn for
/// `note`, through edges of two like second-order Butterworth sections
/// (Linkwitz–Riley), at the ranks' summed power, as taken every `step`
/// samples; its power is measured over the first [`NOISE_MEASURED`], so
/// that a longer note begins as a shorter one does. None where silent.
pub(super) fn reed_noise(
    ranks: &[([f64; 5], Gain)],
    length: usize,
    step: usize,
    rate: u32,
    note: i64,
) -> Option<Vec<f64>> {
    let rate_hz = f64::from(rate);
    let measured = samples_for(NOISE_MEASURED, rate) as usize;
    let mut noise: Option<Vec<f64>> = None;
    for b in 0..NOISE_EDGES.len() {
        let sources: Vec<(f64, Gain)> = ranks
            .iter()
            .filter(|(power, _)| power[b] > 0.0)
            .map(|&(power, gain)| (power[b], gain))
            .collect();
        if sources.is_empty() {
            continue;
        }
        let seed = seed_for(b as i64, seed_for(31, note) & 0xFFFF_FFFF);
        let mut band = steady_noise(length.max(measured), seed);
        let high_pass = butterworth(NOISE_EDGES[b], rate, true);
        let low_pass = NOISE_EDGES
            .get(b + 1)
            .filter(|&&top| top < 0.45 * rate_hz)
            .map(|&top| butterworth(top, rate, false));
        edges_in_place(&mut band, high_pass, low_pass);
        let rms = rms_of(&band, measured);
        if rms == 0.0 {
            continue;
        }
        let noise = noise.get_or_insert_with(|| vec![0.0; length]);
        let scale = 1.0 / rms;
        let level_at = |seconds: f64| {
            let mut sum = 0.0;
            for &(power, gain) in &sources {
                sum += power * gain.at(seconds).powf(2.0);
            }
            sum.sqrt()
        };
        let mut from = level_at(0.0);
        let mut start = 0;
        while start < length {
            let to = level_at((start + step) as f64 / rate_hz);
            let end = length.min(start + step);
            for i in start..end {
                noise[i] +=
                    scale * band[i] * (from + (to - from) * (i - start) as f64 / step as f64);
            }
            from = to;
            start += step;
        }
    }
    noise
}

/// `values` through `high_pass` twice, then `low_pass` twice if given, in
/// place, in one pass.
fn edges_in_place(values: &mut [f64], high_pass: Biquad, low_pass: Option<Biquad>) {
    let Biquad {
        b0: h0,
        b1: h1,
        b2: h2,
        a1: g1,
        a2: g2,
    } = high_pass;
    let Biquad {
        b0: l0,
        b1: l1,
        b2: l2,
        a1: k1,
        a2: k2,
    } = low_pass.unwrap_or(Biquad {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    });
    let (mut x1, mut x2, mut y1, mut y2, mut z1, mut z2) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut w1, mut w2, mut v1, mut v2) = (0.0, 0.0, 0.0, 0.0);
    for value in values {
        let x = *value;
        let y = h0 * x + h1 * x1 + h2 * x2 - g1 * y1 - g2 * y2;
        let z = h0 * y + h1 * y1 + h2 * y2 - g1 * z1 - g2 * z2;
        let w = l0 * z + l1 * z1 + l2 * z2 - k1 * w1 - k2 * w2;
        let v = l0 * w + l1 * w1 + l2 * w2 - k1 * v1 - k2 * v2;
        (x2, x1, y2, y1, z2, z1) = (x1, x, y1, y, z1, z);
        (w2, w1, v2, v1) = (w1, w, v1, v);
        *value = v;
    }
}

/// `puff`, the chiff's puff in dB by MIDI note, at `note`, interpolated
/// in between and held beyond.
pub(super) fn puff_at(puff: &[(i32, f64)], note: f64) -> f64 {
    let (first, last) = (puff[0], puff[puff.len() - 1]);
    if note <= f64::from(first.0) {
        return first.1;
    }
    if note >= f64::from(last.0) {
        return last.1;
    }
    let mut i = 1;
    while f64::from(puff[i].0) < note {
        i += 1;
    }
    let ((from, a), (to, b)) = (puff[i - 1], puff[i]);
    a + (note - f64::from(from)) / f64::from(to - from) * (b - a)
}

/// The chiff of a note at `rate`: one noise for all `ranks` (each its
/// steady power and its puff in dB), through
/// a resonance at 3.5 times the `lowest` of their frequencies, at most
/// 6 kHz, as wide as 3 times it. Steadily each rank's lies `level` dB
/// below its steady tone; it puffs louder by its puff over
/// [`PUFF_SPAN`], falling with [`PUFF_FALL`]. It sounds only while the
/// puff falls by 60 dB, with randomness from `seed`; none if silent.
pub(super) fn chiff_of(
    ranks: &[(f64, f64)],
    lowest: f64,
    level: f64,
    rate: u32,
    seed: i64,
) -> Option<Vec<f64>> {
    let rate_hz = f64::from(rate);
    let window = (PUFF_FALL * 1000f64.ln() * rate_hz).ceil() as usize;
    let mut total = 0.0;
    for &(power, _) in ranks {
        total += power;
    }
    if window == 0 || total == 0.0 || level == f64::NEG_INFINITY {
        return None;
    }
    let mut noise = white_noise(window, seed);
    filter_in_place(
        resonator(math::min(6000.0, 3.5 * lowest), 3.0 * lowest, rate, None),
        &mut noise,
    );
    let noise_rms = rms_of(&noise, noise.len());
    if noise_rms == 0.0 {
        return None;
    }
    let gain = from_db(level) * total.sqrt() / noise_rms;
    let (onset, ending) = (0.002 * rate_hz, 0.005 * rate_hz);
    let boosts: Vec<(f64, f64)> = ranks
        .iter()
        .map(|&(power, puff)| (power / total, boost_for(puff)))
        .collect();
    let chiff = (0..window)
        .map(|i| {
            let at = i as f64;
            let fall = (-at / rate_hz / PUFF_FALL).exp();
            let mut power = 0.0;
            for &(share, boost) in &boosts {
                let swell = 1.0 + boost * fall;
                power += share * swell * swell;
            }
            let left = (window - i) as f64;
            let edge = (if at < onset { rise(at / onset) } else { 1.0 })
                * (if left < ending {
                    rise(left / ending)
                } else {
                    1.0
                });
            gain * power.sqrt() * noise[i] * edge
        })
        .collect();
    Some(chiff)
}

/// The B by which a chiff swells as 1 + B e^(−t / [`PUFF_FALL`]), so that
/// its power over the first [`PUFF_SPAN`] is `puff` dB over its steady
/// power.
fn boost_for(puff: f64) -> f64 {
    if puff <= 0.0 {
        return 0.0;
    }
    const RATIO: f64 = PUFF_FALL / PUFF_SPAN;
    let once = RATIO * (1.0 - (-1.0 / RATIO).exp());
    let twice = RATIO / 2.0 * (1.0 - (-2.0 / RATIO).exp());
    let want = 10f64.powf(puff / 10.0);
    (-2.0 * once + (4.0 * once * once + 4.0 * twice * (want - 1.0)).sqrt()) / (2.0 * twice)
}
