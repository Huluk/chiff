//! A guitar's notes plucked in step with the strings still ringing.
//!
//! The strings are in tune to a fraction of a Hz, and all start to swing alike.
//! So a note whose pitch is a partial of a string that rings on, as C4 over C3,
//! met it anywhere between in step and against it, by the ms at which it was
//! plucked, and stayed so: a note of a tune could lose most of its fundamental.

use core::f64::consts::PI;

use crate::instrument::Guitar;
use crate::instrument::guitar::{Alone, MEET, Swinging};
use crate::plan::melody::Placed;
use crate::plan::slurred;
use crate::sound::Sound;
use crate::time::{Micros, sample_at};

/// How much sooner or later a string is plucked at most. Half a period of 250 Hz:
/// lower notes come close to being in step. Too little to be heard as time.
const MOST: Micros = Micros(2_000);

/// How long after a pluck the two are compared, in s, as it sounds in full; a
/// string damped by then does not count.
const SOUNDS: f64 = 0.1;

/// The highest partial of a string that is compared with the pitch of another.
const HIGHEST: usize = 6;

/// How strong the partials that meet are at least, against the square of a note:
/// weaker ones, some 1 dB either way, move nothing.
const HEARD: f64 = 0.01;

/// As much in step as it can be is near enough to this share, for the sooner or
/// later to be little.
const ENOUGH: f64 = 0.95;

/// Two partials that meet: the product of their sizes, by which angle the later
/// is ahead of the earlier, and their Hz.
struct Meeting {
    size: f64,
    ahead: f64,
    hz: f64,
}

/// A string that rings: its key, its gain, the sample it was plucked at and that it
/// is damped at.
struct Ringing {
    string: Swinging,
    key: u8,
    gain: f64,
    at: u64,
    stops: u64,
}

/// Moves each of `placed`, notes of `guitar` in order of their start, by up to
/// [`MOST`] to where its string swings in step with those that ring; none past
/// sample `end`, where the track ends there.
pub(crate) fn pluck(placed: &mut [Placed], guitar: &Guitar, rate: u32, end: Option<u64>) {
    let sounds = sample_at(Micros((SOUNDS * 1e6) as i64), rate);
    let most = sample_at(MOST, rate) as i64;
    let seconds = |samples: u64| samples as f64 / f64::from(rate);
    let mut ringing: Vec<Ringing> = Vec::new();
    for note in placed {
        let Some(let_go) = note.let_go else {
            continue;
        };
        let slurred = slurred::first_of(&note.clip);
        let (hz, emphasis, seed) = match (note.clip.sound(), &slurred) {
            (_, Some(first)) => (first.hz, first.emphasis, first.seed),
            (Sound::Note(played), None) => (played.hz, played.emphasis, played.seed),
            _ => continue,
        };
        // Slurred, it is compared up to its next pitch.
        let held = slurred.map_or(let_go.held, |first| {
            let_go.held.min(sample_at(first.length, rate) as usize)
        });
        let own = Alone {
            guitar,
            hz,
            emphasis,
            palm: note.clip.sound().palm_mute(),
            seed,
        };
        let Some(own) = own.swinging(rate) else {
            continue;
        };
        let p = &mut note.placement;
        let compared = p.at + sounds;
        ringing.retain(|other| other.stops > compared);
        let mut meetings = Vec::new();
        // The same key is plucked on the same string, which stops for it.
        for other in ringing.iter().filter(|other| other.key != let_go.key) {
            for hz in meets(&own, &other.string) {
                let since = seconds(compared - other.at);
                let (a, b) = (own.at(hz, SOUNDS), other.string.at(hz, since));
                meetings.push(Meeting {
                    size: a.0 * b.0 * other.gain / p.gain,
                    ahead: a.1 - b.1,
                    hz,
                });
            }
        }
        if meetings.iter().map(|m| m.size).sum::<f64>() >= HEARD {
            let by = in_step(&meetings, most, rate);
            let at = p.at.saturating_add_signed(by);
            if end.is_none_or(|end| at.saturating_add(p.count as u64) <= end) {
                p.at = at;
            }
        }
        ringing.push(Ringing {
            string: own,
            key: let_go.key,
            gain: p.gain,
            at: p.at,
            stops: p.at + held as u64,
        });
    }
}

/// The Hz at which the pitch of one of two strings meets a partial of the other.
fn meets(a: &Swinging, b: &Swinging) -> impl Iterator<Item = f64> {
    let pitch = |of: &Swinging| of.partials.first().copied();
    let near = |of: &Swinging, hz: Option<f64>| {
        let hz = hz?;
        let mut lowest = of.partials.iter().take(HIGHEST);
        lowest.find(|&&its| (its - hz).abs() <= MEET).map(|_| hz)
    };
    [near(b, pitch(a)), near(a, pitch(b))].into_iter().flatten()
}

/// By how many samples, up to `most` either way, to pluck a string later for its
/// partials to be in step at their `meetings`: the least that is [`ENOUGH`].
fn in_step(meetings: &[Meeting], most: i64, rate: u32) -> i64 {
    let step = |by: i64| -> f64 {
        let turned = |m: &Meeting| m.ahead - 2.0 * PI * m.hz * by as f64 / f64::from(rate);
        meetings.iter().map(|m| m.size * turned(m).cos()).sum()
    };
    let by = |far: i64| [far, -far].into_iter().map(|by| (by, step(by)));
    let best = (0..=most)
        .flat_map(by)
        .map(|(_, s)| s)
        .fold(f64::MIN, f64::max);
    let enough = if best > 0.0 { ENOUGH * best } else { best };
    let mut nearest = (0..=most).flat_map(by).filter(|&(_, s)| s >= enough);
    nearest.next().map_or(0, |(by, _)| by)
}
