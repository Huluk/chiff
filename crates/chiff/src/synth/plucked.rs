//! Strings plucked by a fingertip, each close to one recorded, over a board or a
//! body that rings with the pluck: the harp's and the cello's.

use core::f64::consts::PI;

use super::additive::finish_tone;
use super::body::{RESONANCES, Soundboard};
use super::curve::{Curve, duration_at, value_at};
use super::let_go::{INAUDIBLE, Level, Ringing, Swing, damping};
#[cfg(feature = "tuning")]
use super::loudness::loudest_of;
use super::loudness::with_dying_loudness;
use super::modal_string::HIGHEST_PARTIAL;
use super::{TAPS, attack_point, double_rate, render_rate, rise};
use crate::math::note_of;
use crate::random::{Random, seed_for, seed_of};
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::time::{Micros, samples_for};

/// A recorded string: its MIDI key and the ways its partials swing, two each
/// where they beat. Of each: its pitch in 100,000ths of that at which the string
/// sounds; its loss in tenths per s, its size falling by e^-loss; its size in
/// hundredths of a dB, as all strings are equally loud; and its phase at the
/// start in thousandths of a turn.
pub type PluckedString<'a> = (u8, &'a [(u32, u16, i16, u16)]);

/// The strings of an instrument; how much a pluck of one differs from its others: the
/// standard deviation of each partial's level in dB, the last also for those
/// above, and of the logarithm of its loss; what an emphasis of 1 adds; how long
/// a string takes to slip off the finger, as [`SLIPS`]; and what rings with it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Strings<'a> {
    pub(crate) recorded: &'a [PluckedString<'a>],
    pub(crate) varies: &'a [f64],
    pub(crate) fades: f64,
    pub(crate) emphasis: Pressed<'a>,
    pub(crate) slips: &'a Curve,
    pub(crate) body: Body<'a>,
}

/// What rings with a pluck but the string.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Body<'a> {
    /// The board the strings drive, that of the piano, as loud as [`BOARD_DB`]
    /// has it.
    Board,
    /// A body that each pluck taps, and by how many dB more at an emphasis of 1.
    Tapped(&'a [Tap], f64),
}

/// A resonance that a pluck taps: its Hz, its loss per s, its level in dB at the
/// start against the string's [`AS_STRONG`] s after it, and its phase there in
/// turns.
pub type Tap = (f64, f64, f64, f64);

/// What an emphasis of 1 adds to the partials of a string, and one of −1 takes
/// away.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pressed<'a> {
    /// To their levels in dB, over the semitones by which they lie above the
    /// string's pitch, or above [`BRIGHTER_FROM`] where that is higher.
    pub(crate) brighter: &'a Curve,
    /// To the logarithm of their losses, by note.
    pub(crate) sooner: &'a Curve,
}

/// Below this many Hz a stronger pluck brightens nothing.
pub(crate) const BRIGHTER_FROM: f64 = 400.0;

/// One string of a plucked tone: sounding at `frequency`, `key` on the strings as
/// they were recorded, touched at `start`, `gain` times as loud as others, plucked
/// with `emphasis` and as `seed` has it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PluckedNote {
    pub(crate) frequency: f64,
    pub(crate) key: f64,
    pub(crate) start: Micros,
    pub(crate) gain: f64,
    pub(crate) emphasis: f64,
    pub(crate) seed: u64,
}

/// How long the finger lies on a string before it slips off.
const TOUCH: Micros = Micros(15_000);

/// How long in ms a harp's string takes to slip off the finger, a raised cosine,
/// by note.
pub(crate) const SLIPS: &Curve = &[(48, 12.0), (62, 6.0), (70, 3.0)];

/// By how many octaves sooner it slips off at an emphasis of 1, and later at −1.
pub(crate) const SLIPS_SOONER: f64 = 1.0;

/// How loud the resonances of the board ring with a pluck, against those of
/// the piano's under its strings, in dB.
pub(crate) const BOARD_DB: f64 = 3.0;

/// How long they are heard, in s: the lowest has fallen by over 60 dB.
const WOOD: f64 = 0.9;

/// The fade at the end of every plucked tone.
const RELEASE: Micros = Micros(80_000);

/// The peak a plucked tone is normalised to before its loudness is set.
const PEAK: f64 = 0.8;

/// Appends a tone of `notes` on the strings of `harp`, `duration` long at
/// `sample_rate`, to `out`: each plays the nearest recorded string and sets a
/// board ringing, rendered at [`render_rate`], faded out over [`RELEASE`] and
/// normalised to [`PEAK`]. Rendered at half of `sample_rate`, the tone has an even number of
/// samples: one fewer than `duration` holds where that number is odd.
pub(crate) fn synthesize_plucked(
    notes: &[PluckedNote],
    sample_rate: u32,
    harp: &Strings,
    duration: Micros,
    out: &mut Vec<f32>,
) {
    let count = samples_for(duration, render_rate(sample_rate)) as usize;
    let mut sound = sound(notes, sample_rate, harp, count, None);
    finish_tone(&mut sound, sample_rate, RELEASE, PEAK, out);
}

/// The gains [`synthesize_plucked`] and then note loudness set the tone of
/// `notes`, `duration` long, to its level by.
pub(crate) fn plucked_level(
    notes: &[PluckedNote],
    sample_rate: u32,
    harp: &Strings,
    duration: Micros,
    scratch: &mut Scratch,
) -> Level {
    let count = samples_for(duration, render_rate(sample_rate)) as usize;
    let sound = sound(notes, sample_rate, harp, count, None);
    Level::of(sound, None, sample_rate, RELEASE, PEAK, scratch)
}

/// `count` samples of the tone [`synthesize_plucked`] gives `notes` from
/// sample `held` on, before it is levelled, a hand laid on the strings there
/// stopping them: they fall to 1/e every `stopped` s, and those not plucked by
/// then stay silent. The board rings on.
pub(crate) fn plucked_let_go(
    notes: &[PluckedNote],
    sample_rate: u32,
    harp: &Strings,
    held: usize,
    count: usize,
    stopped: f64,
) -> Vec<f64> {
    let times = (sample_rate / render_rate(sample_rate)) as usize;
    // A little after `held`, where the interpolation to the full rate no
    // longer reaches back before it.
    let from = held.div_ceil(times) + TAPS;
    let until = (held + count).div_ceil(times) + TAPS;
    let stop = Some((from, stopped));
    sound(notes, sample_rate, harp, until, stop)[held..held + count].to_vec()
}

/// How long the string at `hz` takes to slip off the finger at `emphasis`.
fn slips_in(slip: &Curve, hz: f64, emphasis: f64) -> Micros {
    let slips_in = duration_at(slip, hz);
    if emphasis == 0.0 {
        return slips_in;
    }
    let times = 2f64.powf(-SLIPS_SOONER * emphasis);
    Micros((slips_in.0 as f64 * times).round() as i64)
}

/// When the string at `hz`, touched at 0 and plucked at `emphasis`, is heard
/// to start: as it slips off the finger within `slips`, as [`SLIPS`].
pub(crate) fn attack_point(slips: &Curve, hz: f64, emphasis: f64) -> Micros {
    Micros(TOUCH.0 + attack_point::of_rise(slips_in(slips, hz, emphasis)).0)
}

/// How long the release of a stopped string sounds, and the fade at its end.
pub(crate) const STOPS_FOR: Micros = Micros(300_000);
const STOP_FADE: Micros = Micros(100_000);

/// Appends `strings` of `harp` plucked, `length` long, at note loudness to `out`;
/// returns how many samples it appended.
pub(crate) fn render(
    harp: &Strings,
    strings: &[PluckedNote],
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    synthesize_plucked(strings, rate, harp, length, out);
    let last = strings.iter().map(|s| s.start).max().unwrap_or(Micros(0));
    with_dying_loudness(&mut out[start..], last, rate, &mut scratch.values);
    out.len() - start
}

/// What [`render`] gives `strings` from sample `held` on, all falling to 1/e every
/// `stopped` s from there, at the level it gives them over `length`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stop(
    harp: &Strings,
    strings: &[PluckedNote],
    length: Micros,
    held: usize,
    stopped: f64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let level = Level::held(scratch, |scratch| {
        plucked_level(strings, rate, harp, length, scratch)
    });
    let count = samples_for(STOPS_FOR, rate) as usize;
    let sound = plucked_let_go(strings, rate, harp, held, count, stopped);
    level.finish(&sound, samples_for(STOP_FADE, rate) as usize, out);
    count
}

/// The tone of [`synthesize_plucked`], `count` samples at the rate it is
/// rendered at, before it fades and is levelled; the strings stopped from a
/// sample there on, falling to 1/e within a time in s, where given.
fn sound(
    notes: &[PluckedNote],
    sample_rate: u32,
    harp: &Strings,
    count: usize,
    stop: Option<(usize, f64)>,
) -> Vec<f64> {
    let rate = render_rate(sample_rate);
    let mut sound = vec![0.0; count];
    let mut wood = vec![0.0; count];
    let board = match harp.body {
        Body::Board => Some(Soundboard::new(rate, RESONANCES, None)),
        Body::Tapped(..) => None,
    };
    for note in notes {
        let slips = samples_for(note.start, rate) + samples_for(TOUCH, rate);
        let slips = slips as usize;
        if slips >= stop.map_or(count, |(from, _)| from) {
            continue;
        }
        let ringing = swings(note, rate, harp);
        let left = &mut sound[slips..];
        let lasts = ringing.lasts().min(left.len());
        let slips_in = slips_in(harp.slips, note.frequency, note.emphasis);
        let fade = samples_for(slips_in, rate) as usize;
        let swelling = |ringing: &Ringing, count: usize| {
            let mut tone = ringing.force(0, count, count, 1.0);
            for (i, tone) in tone.iter_mut().take(fade).enumerate() {
                *tone *= rise(i as f64 / fade as f64);
            }
            tone
        };
        let tone = swelling(&ringing, lasts);
        let wood = &mut wood[slips..];
        let rings = wood.len().min((WOOD * f64::from(rate)) as usize);
        let Some(board) = &board else {
            for (wood, tapped) in wood
                .iter_mut()
                .zip(swelling(&tapped(note, rate, harp), rings))
            {
                *wood += note.gain * tapped;
            }
            for (value, tone) in left.iter_mut().zip(tone) {
                *value += note.gain * tone;
            }
            continue;
        };
        // What the board swings once plucked, but for what it adds to the
        // partials, which the recordings hold.
        let mut force = tone.clone();
        force.resize(rings, 0.0);
        let mut rung = vec![0.0; rings];
        board.drive(&force, &mut rung);
        let carried = swelling(&ringing.carried(board), rings);
        for ((wood, rung), carried) in wood.iter_mut().zip(rung).zip(carried) {
            *wood += from_db(BOARD_DB) * note.gain * (rung - carried);
        }
        for (value, tone) in left.iter_mut().zip(tone) {
            *value += note.gain * tone;
        }
    }
    if let Some((from, seconds)) = stop {
        let falls = damping(seconds, rate);
        let mut left = 1.0;
        for value in sound.iter_mut().skip(from) {
            left *= falls;
            *value *= left;
        }
    }
    for (s, w) in sound.iter_mut().zip(&wood) {
        *s += w;
    }
    if rate == sample_rate {
        sound
    } else {
        double_rate(&sound)
    }
}

/// The first 0.8 s of a note at `hz` on `string`, before it is levelled, at 48
/// kHz; its loudness in LUFS and its peak. The string slips off the finger
/// within `slip` ms, if given, else as `of` has it, whose body rings with it.
#[cfg(feature = "tuning")]
pub(crate) fn heard_on(
    of: &Strings,
    string: PluckedString<'_>,
    hz: f64,
    slip: Option<f64>,
) -> (Vec<f64>, f64, f64) {
    const RATE: u32 = 48_000;
    let slip = slip.map(|ms| [(0, ms)]);
    let note = PluckedNote {
        frequency: hz,
        key: note_of(hz),
        start: Micros(0),
        gain: 1.0,
        emphasis: 0.0,
        seed: 0,
    };
    // As the string is on the whole.
    let string = Strings {
        recorded: &[string],
        varies: &[],
        fades: 0.0,
        emphasis: Pressed {
            brighter: &[(0, 0.0)],
            sooner: &[(0, 0.0)],
        },
        slips: slip.as_ref().map_or(of.slips, |slip| slip),
        body: of.body,
    };
    let sound = sound(&[note], RATE, &string, RATE as usize * 2 / 5, None);
    let peak = sound.iter().fold(0.0, |most: f64, v| most.max(v.abs()));
    let loudness = loudest_of(&sound, RATE, &mut Vec::new());
    (sound, loudness, peak)
}

/// The recorded string of `harp` nearest to `key`.
fn nearest<'a>(key: f64, harp: &[PluckedString<'a>]) -> PluckedString<'a> {
    let off = |string: &PluckedString| (f64::from(string.0) - key).abs();
    let mut best = harp[0];
    for &string in harp {
        if off(&string) < off(&best) {
            best = string;
        }
    }
    best
}

/// The number of the partial that swings at `ratio` times its string's pitch.
pub fn partial_of(ratio: f64) -> f64 {
    // Stiffness raises none in the recordings by half a partial.
    ratio.round().max(1.0)
}

/// When the partials of a pluck are as strong together as the string's, in s.
const AS_STRONG: f64 = 0.06;

/// The power of `string`'s swings, their pitches, losses, sizes and phases,
/// together.
fn power(string: &[(f64, f64, f64, f64)]) -> f64 {
    let swings = string.iter();
    let powers = swings.map(|&(_, loss, size, _)| (size * (-loss * AS_STRONG).exp()).powi(2));
    powers.sum::<f64>()
}

/// Sizes `string` so that its power is `before` again.
fn as_strong(string: &mut [(f64, f64, f64, f64)], before: f64) {
    let after = power(string);
    if after > 0.0 {
        let gain = (before / after).sqrt();
        string.iter_mut().for_each(|swing| swing.2 *= gain);
    }
}

/// `string`, sounding at `hz`, plucked with `emphasis`: stronger, its high
/// partials are louder against the others, and all fall sooner; together they
/// are as strong.
fn pressed(string: &mut [(f64, f64, f64, f64)], by: &Pressed, hz: f64, emphasis: f64) {
    let before = power(string);
    let from = note_of(hz.max(BRIGHTER_FROM));
    for (ratio, loss, size, _) in string.iter_mut() {
        let note = note_of(hz * *ratio);
        *size *= from_db(emphasis * value_at(by.brighter, note - from));
        *loss *= (emphasis * value_at(by.sooner, note)).exp();
    }
    as_strong(string, before);
}

/// `string`, its swings' pitches, losses, sizes and phases, as one pluck has
/// it: each partial somewhat stronger or weaker and falling faster or slower
/// than on the whole, by `harp`'s spread and `seed`, all together as strong.
fn plucked(string: &mut [(f64, f64, f64, f64)], harp: &Strings, seed: i64) {
    let Some(&last) = harp.varies.last() else {
        return;
    };
    let before = power(string);
    for (ratio, loss, size, _) in string.iter_mut() {
        // The swings of a partial are of one string: they vary together.
        let partial = partial_of(*ratio);
        let mut random = Random::new(seed_for(partial as i64, seed));
        let mut normal = || {
            let sum: f64 = (0..3).map(|_| random.next_double()).sum();
            // No pluck far from the others.
            (2.0 * sum - 3.0).clamp(-2.0, 2.0)
        };
        let level = harp.varies.get(partial as usize - 1).unwrap_or(&last);
        *size *= from_db(level * normal());
        *loss *= (harp.fades * normal()).exp();
    }
    as_strong(string, before);
}

/// The swings of the body of `harp` that `note` taps, none on a board.
fn tapped(note: &PluckedNote, rate: u32, harp: &Strings) -> Ringing {
    let Body::Tapped(taps, stronger) = harp.body else {
        return Ringing::free(Vec::new(), 0.0);
    };
    let (_, string) = nearest(note.key, harp.recorded);
    let swings = string.iter().map(|&(_, loss, size, _)| {
        let size = from_db(f64::from(size) / 100.0);
        (0.0, f64::from(loss) / 10.0, size, 0.0)
    });
    let string = power(&swings.collect::<Vec<_>>()).sqrt();
    let taps: Vec<Swing> = taps
        .iter()
        .filter(|tap| tap.0 < HIGHEST_PARTIAL * f64::from(rate))
        .map(|&(hz, loss, level, phase)| {
            let size = string * from_db(level + stronger * note.emphasis);
            Swing::new(size, 2.0 * PI * phase, hz, loss, rate)
        })
        .collect();
    Ringing::free(taps, INAUDIBLE * string)
}

/// The string of `harp` nearest to `note`, sounding at its pitch: its
/// partials below [`HIGHEST_PARTIAL`] of `rate`, the first in any case.
fn swings(note: &PluckedNote, rate: u32, harp: &Strings) -> Ringing {
    let frequency = note.frequency;
    let (_, string) = nearest(note.key, harp.recorded);
    let highest = HIGHEST_PARTIAL * f64::from(rate) / frequency;
    let kept = string.iter().filter_map(|&(ratio, loss, size, phase)| {
        let (ratio, loss) = (f64::from(ratio) / 1e5, f64::from(loss) / 10.0);
        let size = from_db(f64::from(size) / 100.0);
        let phase = 2.0 * PI * f64::from(phase) / 1000.0;
        (ratio < highest || partial_of(ratio) == 1.0).then_some((ratio, loss, size, phase))
    });
    let mut kept: Vec<_> = kept.collect();
    if note.emphasis != 0.0 {
        pressed(&mut kept, &harp.emphasis, frequency, note.emphasis);
    }
    plucked(
        &mut kept,
        harp,
        seed_for(seed_of(frequency), note.seed as i64),
    );
    let swings: Vec<Swing> = kept
        .iter()
        .map(|&(ratio, loss, size, phase)| Swing::new(size, phase, ratio * frequency, loss, rate))
        .collect();
    let whole: f64 = kept.iter().map(|&(_, _, size, _)| size * size).sum();
    Ringing::free(swings, INAUDIBLE * whole.sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A string is about as loud among others whatever its emphasis: a chord's
    /// balance is left to its accent.
    #[test]
    fn is_as_loud_with_any_emphasis() {
        let string = [
            (100_000, 20, 0, 0),
            (200_300, 30, -300, 0),
            (300_900, 45, -900, 0),
            (402_000, 60, -1200, 0),
            (603_000, 80, -1500, 0),
        ];
        let harp = Strings {
            recorded: &[(60, &string)],
            varies: &[],
            fades: 0.0,
            emphasis: Pressed {
                brighter: &[(0, 0.0), (12, 8.0)],
                sooner: &[(0, 0.5)],
            },
            slips: SLIPS,
            body: Body::Board,
        };
        let loud = |emphasis: f64| {
            let note = PluckedNote {
                frequency: 262.0,
                key: 60.0,
                start: Micros(0),
                gain: 1.0,
                emphasis,
                seed: 0,
            };
            let sound = sound(&[note], 48_000, &harp, 24_000, None);
            super::super::loudness::loudest_of(&sound, 48_000, &mut Vec::new())
        };
        for emphasis in [-1.0, 1.0] {
            let off = loud(emphasis) - loud(0.0);
            assert!(off.abs() < 1.5, "{emphasis}: {off}");
        }
    }
}
