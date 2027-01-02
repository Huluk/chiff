//! How a cellist leads the bows of a run, read off its notes: where its phrases
//! end, by its long notes, leaps and rests; how each rises to its climax and
//! falls; and how each bow grows into the next, but for the last of a phrase,
//! which fades.

use super::SLUR_LIMIT;
use super::bow::Bowed;
use crate::random::{Random, seed_for, seed_of};
use crate::synth::rise;
use crate::time::samples_for;

/// How long a phrase is by itself, in seconds, and how much a phrase twice or
/// half as long counts against it, beside the strongest boundary.
pub(super) const PHRASE: (f64, f64) = (6.0, 0.3);

/// How much a leap, a long note and a rest count as the end of a phrase.
pub(super) const ENDS: (f64, f64, f64) = (0.25, 0.5, 0.25);

/// How far a phrase falls from its climax to either end, in dB.
pub(super) const ARCS: f64 = 7.0;

/// Where in a phrase its climax is, as a share, about, at the earliest and at the
/// latest: the highest note there.
pub(super) const CLIMAX: (f64, f64, f64) = (0.7, 0.35, 0.9);

/// How many dB a bow is stronger for each semitone it lies higher.
pub(super) const HIGHER: f64 = 0.25;

/// By how many dB a bow grows into the next, on the way to the climax and after
/// it; from how many seconds on it is long and rounds off, after what share of
/// it and by how many dB.
pub(super) const GROWS: (f64, f64) = (7.0, 4.0);
pub(super) const ROUNDS: (f64, f64, f64) = (1.2, 0.7, 2.0);

/// By how many dB the last bow of a phrase fades, for its first second and for
/// each more, and at most.
pub(super) const FADES: (f64, f64, f64) = (5.0, 2.5, 10.0);

/// How a bow is led that starts on the upper or lower note of an ornament, as one
/// leaned on or a trill, and holds it for a while: it presses on that note and stays
/// so, as the notes after it are softer by themselves. How many dB below its fullest
/// it starts and ends, and where it is fullest, as a share.
pub(super) const LEANS: (f64, f64, f64) = (1.5, 0.0, 0.2);

/// How far below that of another bow its fullest is, as a share of what that grows by.
pub(super) const LEANS_BELOW: f64 = 0.5;

/// A short bow is detached where the string rests after it or the next repeats its
/// pitch, and at least half of the bows around it, so many either way, are so
/// too: up to how many seconds it is short before a rest, and how long that is at
/// the least; and up to how many it is short before its own pitch.
pub(super) const DETACHED: (f64, f64) = (1.0, 0.03);
pub(super) const REPEATED: f64 = 0.5;
pub(super) const AROUND: usize = 3;

/// A detached bow is at its fullest so many seconds after its start, and fades by
/// so many dB until it ends.
pub(super) const DETACHED_FADES: (f64, f64) = (0.09, 11.0);

/// How long a bow is, in seconds, that has the time for all this.
pub(super) const HAS_TIME: f64 = 0.4;

/// How many dB a bow is stronger or weaker than all this at most, by itself.
pub(super) const BOW_OWN: f64 = 0.6;

/// How strong the bows of a run are together, in dB beside bows that are all
/// alike, and at most how much stronger one is.
pub(super) const TOGETHER: (f64, f64) = (-1.0, 3.0);

/// A bow of a run, from sample `start` to `end`, at its fullest `level` dB; how
/// far below that it is as it starts and as it ends, and where it is fullest, as a
/// share.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Led {
    pub(super) start: usize,
    end: usize,
    level: f64,
    from: f64,
    to: f64,
    fullest: f64,
    /// Whether it is the first of a phrase.
    pub(super) opens: bool,
}

impl Led {
    /// It from sample `start` on.
    pub(super) fn starting(self, start: usize) -> Led {
        let end = start + (self.end - self.start);
        Led { start, end, ..self }
    }

    /// All it is but where, for the id of what it sounds in.
    pub(super) fn shape(&self) -> [f64; 4] {
        [self.level, self.from, self.to, self.fullest]
    }

    /// How strong the bow is at sample `at`, in dB.
    pub(super) fn at(&self, at: usize) -> f64 {
        let long = self.end.saturating_sub(self.start).max(1) as f64;
        let past = (at.saturating_sub(self.start) as f64 / long).min(1.0);
        let below = if past < self.fullest {
            self.from * (1.0 - past / self.fullest)
        } else {
            self.to * rise((past - self.fullest) / (1.0 - self.fullest).max(1e-9))
        };
        self.level - below
    }
}

/// A bow as it is written, in seconds and semitones: its first and its last note.
#[derive(Debug, Clone, Copy)]
struct Written {
    start: f64,
    end: f64,
    first: f64,
    last: f64,
}

/// How much `changes`, one between each bow and the next, stand out from those
/// around them, from 0 to 1.
fn standing_out(changes: &[f64]) -> Vec<f64> {
    let differ = |a: f64, b: f64| {
        if a + b > 0.0 {
            (a - b).abs() / (a + b)
        } else {
            0.0
        }
    };
    let out: Vec<f64> = (0..changes.len())
        .map(|i| {
            let before = i
                .checked_sub(1)
                .map_or(0.0, |k| differ(changes[k], changes[i]));
            let after = changes.get(i + 1).map_or(0.0, |&c| differ(changes[i], c));
            changes[i] * (before + after)
        })
        .collect();
    let most = out.iter().copied().fold(0.0, f64::max);
    out.iter()
        .map(|x| if most > 0.0 { x / most } else { 0.0 })
        .collect()
}

/// The first bow of each phrase, and one past the last: where leaps, long notes
/// and rests part them best into phrases of about the length wanted.
fn phrases(bows: &[Written]) -> Vec<usize> {
    let pairs = || bows.windows(2);
    let leaps: Vec<f64> = pairs()
        .map(|w| (w[1].first - w[0].last).abs().round())
        .collect();
    let longs: Vec<f64> = pairs().map(|w| w[1].start - w[0].start).collect();
    let rests: Vec<f64> = pairs()
        .map(|w| w[1].start - w[0].end)
        .map(|rest| if rest < 0.05 { 0.0 } else { rest })
        .collect();
    let (leaps, longs, rests) = (
        standing_out(&leaps),
        standing_out(&longs),
        standing_out(&rests),
    );
    let ends: Vec<f64> = (0..leaps.len())
        .map(|i| ENDS.0 * leaps[i] + ENDS.1 * longs[i] + ENDS.2 * rests[i])
        .collect();
    let most = ends.iter().copied().fold(1e-9, f64::max);
    // The best way to part the first so many bows, and where its last phrase starts.
    let mut best = vec![(0.0, 0)];
    for to in 1..=bows.len() {
        let end = ends.get(to - 1).map_or(0.0, |end| end / most);
        let mut found = (f64::NEG_INFINITY, to - 1);
        for from in (0..to).rev() {
            let long = (bows[to - 1].end - bows[from].start).max(1e-3);
            let off = (long / PHRASE.0).log2();
            let alone = if to - from < 2 { 0.5 } else { 0.0 };
            let worth = best[from].0 + end - PHRASE.1 * off * off - alone;
            if worth > found.0 {
                found = (worth, from);
            }
            // Longer ones only get worse.
            if long > 8.0 * PHRASE.0 {
                break;
            }
        }
        best.push(found);
    }
    let mut parts = vec![bows.len()];
    while let Some(&to) = parts.last().filter(|&&to| to > 0) {
        parts.push(best[to].1);
    }
    parts.reverse();
    parts
}

/// Which of `bows` are detached.
fn detached(bows: &[Written]) -> Vec<bool> {
    let parted: Vec<bool> = (0..bows.len())
        .map(|k| {
            let bow = &bows[k];
            let long = bow.end - bow.start;
            bows.get(k + 1).is_some_and(|next| {
                let rests = next.start - bow.end >= DETACHED.1;
                let repeats = (next.first - bow.last).abs() < 0.5;
                (rests && long <= DETACHED.0) || (repeats && long <= REPEATED)
            })
        })
        .collect();
    (0..bows.len())
        .map(|k| {
            // The last bow of a run is as those before it.
            let around = &parted[k.saturating_sub(AROUND)..(k + AROUND + 1).min(parted.len())];
            let many = around.iter().filter(|&&parted| parted).count();
            let ends = k + 1 == bows.len() && bows[k].end - bows[k].start <= DETACHED.0;
            (parted[k] || ends) && 2 * many >= around.len()
        })
        .collect()
}

/// How each bow of `notes`, a run at `rate`, is led; none for a single bow. Read
/// off `written`, the Hz of each note, or of the one that it ornaments.
pub(super) fn lead(notes: &[Bowed], written: &[f64], rate: u32) -> Vec<Led> {
    let slur_limit = samples_for(SLUR_LIMIT, rate) as usize;
    let leans = |first: usize| {
        let note = &notes[first];
        note.hz != written[first] && note.written_end - note.written >= slur_limit
    };
    let semitones: Vec<f64> = written.iter().map(|hz| 12.0 * hz.log2()).collect();
    let seconds = |samples: usize| samples as f64 / f64::from(rate);
    // The first and the last note of each bow.
    let mut bows: Vec<(usize, usize)> = Vec::new();
    for (i, note) in notes.iter().enumerate() {
        match bows.last_mut() {
            Some(bow) if note.slurred => bow.1 = i,
            _ => bows.push((i, i)),
        }
    }
    if bows.len() < 2 {
        return Vec::new();
    }
    let strokes: Vec<Written> = bows
        .iter()
        .map(|&(first, last)| Written {
            start: seconds(notes[first].written),
            end: seconds(notes[last].written_end),
            first: semitones[first],
            last: semitones[last],
        })
        .collect();
    let mut drawn = Random::new(seed_for(-62, seed_for(seed_of(notes[0].hz), notes[0].seed)));
    let detached = detached(&strokes);
    let mut led = Vec::new();
    for part in phrases(&strokes).windows(2) {
        let phrase = &strokes[part[0]..part[1]];
        let last = phrase.len() - 1;
        let begun = phrase[0].start;
        // The phrase has fallen as its last bow starts.
        let whole = if last > 0 {
            phrase[last].start
        } else {
            phrase[0].end
        } - begun;
        let along = |bow: &Written| (0.5 * (bow.start + bow.end) - begun) / whole.max(1e-3);
        let mean = phrase.iter().map(|bow| bow.first).sum::<f64>() / phrase.len() as f64;
        let near = |bow: &Written| -(along(bow) - CLIMAX.0).abs();
        let climax = phrase[..last]
            .iter()
            .filter(|bow| (CLIMAX.1..=CLIMAX.2).contains(&along(bow)))
            .max_by(|a, b| {
                let higher = a.first.round().total_cmp(&b.first.round());
                higher.then(near(a).total_cmp(&near(b)))
            })
            .map_or(CLIMAX.0, along);
        for (k, bow) in phrase.iter().enumerate() {
            let long = bow.end - bow.start;
            let time = (long / HAS_TIME).min(1.0);
            let at = along(bow);
            let off = if at < climax {
                (climax - at) / climax
            } else {
                ((at - climax) / (1.0 - climax)).min(1.0)
            };
            let own = BOW_OWN * (2.0 * drawn.next_double() - 1.0);
            let mut level = HIGHER * (bow.first - mean) - ARCS * off * off + own;
            let grows = time * if at <= climax { GROWS.0 } else { GROWS.1 };
            let (from, to, fullest) = if detached[part[0] + k] {
                let fullest = (DETACHED_FADES.0 / long.max(1e-3)).min(0.4);
                (2.0, DETACHED_FADES.1 * (long / 0.25).min(1.0), fullest)
            } else if k == last {
                let fades = FADES.0 * long.min(1.0) + FADES.1 * (long - 1.0).max(0.0);
                (1.0, fades.min(FADES.2), 0.1)
            } else if leans(bows[part[0] + k].0) {
                // As strong there as a bow that grows is on the whole.
                level -= LEANS_BELOW * grows;
                LEANS
            } else {
                if long > ROUNDS.0 {
                    (grows, ROUNDS.2, ROUNDS.1)
                } else {
                    (grows, 0.0, 0.92)
                }
            };
            let (first, end) = bows[part[0] + k];
            led.push(Led {
                start: notes[first].start,
                end: notes[end].end,
                level,
                from,
                to,
                fullest,
                opens: k == 0,
            });
        }
    }
    let (mut power, mut time) = (0.0, 0.0);
    for (led, stroke) in led.iter().zip(&strokes) {
        let long = stroke.end - stroke.start;
        power += long * 10f64.powf(led.level / 10.0);
        time += long;
    }
    if power > 0.0 {
        let off = TOGETHER.0 - 10.0 * (power / time).log10();
        for led in &mut led {
            led.level = (led.level + off).min(TOGETHER.1);
        }
    }
    led
}

#[cfg(test)]
mod tests {
    use super::super::strings::string_of;
    use super::*;

    const RATE: u32 = 48_000;

    /// A run of notes, each a key, how long it sounds and rests, in seconds.
    fn run(notes: &[(i32, f64, f64)], seed: i64) -> Vec<Led> {
        let (mut at, mut ahead) = (0.0, 0.0);
        let samples = |s: f64| (s * f64::from(RATE)) as usize;
        let bowed: Vec<Bowed> = notes
            .iter()
            .map(|&(key, long, rest)| {
                let (written, start) = (samples(at), samples(at - ahead));
                let end = samples(at + long);
                at += long + rest;
                ahead = f64::min(0.035, rest / 2.0);
                Bowed {
                    hz: 440.0 * (f64::from(key - 69) / 12.0).exp2(),
                    string: string_of(f64::from(key)),
                    open: false,
                    share: 1.0,
                    under: false,
                    start,
                    written,
                    end,
                    written_end: end,
                    slurred: false,
                    attack: 1_000,
                    joined: rest == 0.0,
                    fresh: start == 0,
                    seed,
                }
            })
            .collect();
        let hz: Vec<f64> = bowed.iter().map(|note| note.hz).collect();
        lead(&bowed, &hz, RATE)
    }

    /// How much stronger a bow is at its end than soon after its start, in dB.
    fn grows(led: &Led) -> f64 {
        let soon = led.start + (led.end - led.start) / 8;
        led.at(led.end) - led.at(soon)
    }

    /// Two lines that end on a long note: the bows grow, but for the last of each,
    /// which fades, whatever the seed; and each line is strongest inside.
    #[test]
    fn phrases_by_its_notes() {
        let line = [50, 52, 55, 57, 55, 52].map(|key| (key, 0.6, 0.0));
        let mut tune = line.to_vec();
        tune.push((50, 2.0, 0.0));
        let one = tune.len();
        tune.extend(tune.clone());
        for seed in 0..20 {
            let led = run(&tune, seed);
            for (k, led) in led.iter().enumerate() {
                let last = k % one == one - 1;
                assert_eq!(grows(led) < 0.0, last, "{seed}: {k} {}", grows(led));
            }
            for line in led.chunks(one) {
                let most = (0..one).max_by(|&a, &b| line[a].level.total_cmp(&line[b].level));
                assert_eq!(most, Some(3), "{seed}");
                assert!(line[one - 1].level < line[3].level - 4.0);
            }
        }
    }

    /// Notes parted by rests, or short and of one pitch, fade; the same joined grow.
    #[test]
    fn fades_detached_notes() {
        let keys = [45, 47, 48, 50, 52, 48, 52, 50];
        let fading = |notes: &[(i32, f64, f64)]| {
            let led = run(notes, 1);
            led.iter().filter(|led| grows(led) < -6.0).count()
        };
        assert_eq!(fading(&keys.map(|key| (key, 0.35, 0.2))), 8);
        // However soon the bow is back on the string.
        assert_eq!(fading(&keys.map(|key| (key, 0.35, 0.04))), 8);
        assert_eq!(fading(&[(50, 0.35, 0.0); 8]), 8);
        assert!(fading(&keys.map(|key| (key, 0.35, 0.0))) <= 1);
        // One rest does not make a song staccato.
        let mut sung = keys.map(|key| (key, 0.35, 0.0));
        sung[3].2 = 0.1;
        assert!(fading(&sung) <= 1);
    }

    /// A bow that starts on a held note of an ornament is fullest there; on a short
    /// one it grows as without.
    #[test]
    fn presses_on_a_leaned_note() {
        let hz = |key: i32| 440.0 * (f64::from(key - 69) / 12.0).exp2();
        let leaned = |ms: usize| {
            let lengths = [600, 600, 600, ms, 900 - ms, 600, 1200];
            let keys = [50, 52, 53, 57, 55, 53, 50];
            let mut start = 0;
            let mut notes = Vec::new();
            for (k, (key, length)) in keys.into_iter().zip(lengths).enumerate() {
                let end = start + length * RATE as usize / 1000;
                notes.push(Bowed {
                    hz: hz(key),
                    string: string_of(f64::from(key)),
                    open: false,
                    share: 1.0,
                    under: false,
                    start,
                    written: start,
                    end,
                    written_end: end,
                    slurred: k == 4,
                    attack: 1_000,
                    joined: k < 6,
                    fresh: k == 0,
                    seed: 1,
                });
                start = end;
            }
            let mut written: Vec<f64> = notes.iter().map(|note| note.hz).collect();
            written[3] = hz(55);
            lead(&notes, &written, RATE)[3]
        };
        let (held, short) = (leaned(450), leaned(90));
        assert!(grows(&held).abs() < 1.0, "{}", grows(&held));
        assert!(grows(&short) > 2.0, "{}", grows(&short));
        // Not louder for it: between how the other starts and ends.
        let strong = held.at(held.end);
        assert!(short.at(short.start) < strong && strong < short.at(short.end) - 1.0);
    }

    #[test]
    fn leaves_a_single_bow_alone() {
        assert!(run(&[(50, 1.0, 0.0)], 1).is_empty());
        assert!(run(&[], 1).is_empty());
    }

    #[test]
    fn leads_bows_of_no_length() {
        for led in run(&[(50, 0.0, 0.0), (52, 0.0, 0.0)], 1) {
            assert!(led.level < TOGETHER.1, "{}", led.level);
        }
    }
}
