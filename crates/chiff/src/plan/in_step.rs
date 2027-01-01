//! A guitar's notes plucked in step with the strings still ringing.
//!
//! The strings are in tune to a fraction of a Hz, and all start to swing alike.
//! So a note whose pitch is a partial of a string that rings on, as C4 over C3,
//! met it anywhere between in step and against it, by the ms at which it was
//! plucked, and stayed so: a note of a tune could lose most of its fundamental.
//! A string that is just let go meets the next note likewise, for some ms: a note on the
//! same key, or a semitone or two from it, could start with a gap, heard as late.

use core::f64::consts::PI;

use crate::instrument::Guitar;
use crate::instrument::guitar::{Alone, MEET, Swinging, attack_point, last_swinging};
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

/// How long after a note is heard to start it is compared with the pitch of a string
/// let go for it, in s: as the one falls and the other has risen.
const OVER: f64 = 0.004;

/// How fast a string that is let go falls to 1/e, in s, and how long it counts. One
/// plucked again on the same key is let go some 33 ms before that is heard.
const FALLS: f64 = 0.02;
const GONE: f64 = 0.05;

/// How far in Hz the pitch of a string let go lies from a note at most: further off,
/// they beat too fast to leave a gap.
const BEATS: f64 = 50.0;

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
    /// The sample it is let go at; where notes are slurred on it, after the last.
    let_go: u64,
    last: Option<Last>,
}

/// The last of notes slurred on a string: how many s after the pluck it starts, and
/// its gain.
struct Last {
    string: Swinging,
    from: f64,
    gain: f64,
}

impl Ringing {
    /// Its pitch as it is let go, `since` s after its pluck: its Hz, size and angle.
    fn ends(&self, since: f64) -> Option<(f64, f64, f64)> {
        let (string, from, gain) = match &self.last {
            Some(last) => (&last.string, last.from, last.gain),
            None => (&self.string, 0.0, self.gain),
        };
        let (hz, size, angle) = string.pitch_at(since - from)?;
        Some((hz, size * gain, angle))
    }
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
            (Some(Sound::Note(played)), None) => (played.hz, played.emphasis, played.seed),
            _ => continue,
        };
        // Slurred, it is compared up to its next pitch.
        let held = slurred.map_or(let_go.held, |first| {
            let_go.held.min(sample_at(first.length, rate) as usize)
        });
        let alone = Alone {
            guitar,
            hz,
            emphasis,
            palm: note.clip.palm_mute(),
            seed,
        };
        let Some(own) = alone.swinging(rate) else {
            continue;
        };
        let p = &mut note.placement;
        let compared = p.at + sounds;
        let starts = attack_point(guitar, false, emphasis).0 as f64 / 1e6 + OVER;
        let heard = p.at + (starts * f64::from(rate)) as u64;
        let gone = (GONE * f64::from(rate)) as u64;
        ringing.retain(|other| other.stops > compared || other.let_go + gone > heard);
        let mut meetings = Vec::new();
        for other in &ringing {
            // The same key is plucked on the same string, which is let go for it.
            if other.key == let_go.key || other.stops <= compared {
                meetings.extend(ending(&own, starts, other, heard, p.gain, rate));
                continue;
            }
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
        let slurred = slurred::string_of(&note.clip).zip(alone.swinging(rate));
        let last = slurred.map(|(string, first)| {
            let (from, string) = last_swinging(guitar, &string, first, rate);
            let level = p.glides.last().map_or(p.level, |glide| glide.to);
            Last {
                string,
                from,
                gain: p.gain * level / p.level,
            }
        });
        ringing.push(Ringing {
            string: own,
            let_go: p.at + let_go.held as u64,
            last,
            key: let_go.key,
            gain: p.gain,
            at: p.at,
            stops: p.at + held as u64,
        });
    }
}

/// How `own`, plucked at a gain of `gain` and heard `starts` s later, at sample
/// `heard`, meets `other`, let go about then.
fn ending(
    own: &Swinging,
    starts: f64,
    other: &Ringing,
    heard: u64,
    gain: f64,
    rate: u32,
) -> Option<Meeting> {
    let seconds = |samples: u64| samples as f64 / f64::from(rate);
    let (hz, size, angle) = own.pitch_at(starts)?;
    let (its, others, at) = other.ends(seconds(heard.checked_sub(other.at)?))?;
    let falls = (-seconds(heard.saturating_sub(other.let_go)) / FALLS).exp();
    ((its - hz).abs() <= BEATS).then(|| Meeting {
        size: size * others * falls / gain,
        ahead: angle - at,
        hz,
    })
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
