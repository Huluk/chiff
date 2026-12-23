//! Expression a pianist adds unasked: how loud, and so how bright, each
//! note is struck, how far the accompaniment trails the melody, and the
//! pedal, all from the notes alone.
//!
//! The rules are of the kind of the KTH rules for musical performance
//! (Friberg, Bresin and Sundberg 2006: phrase arches, high notes louder,
//! long notes louder), phrases found by the boundary strengths of
//! Cambouropoulos (2001). Their amounts are set by judgement, not fitted
//! to recordings. The beat is never bent, as other tracks share it.

use crate::instrument::piano;
use crate::math;
use crate::random::Random;
use crate::signal::from_db;
use crate::time::Micros;

/// The least rest that always ends a phrase, in written time.
pub(crate) const PHRASE_GAP: Micros = Micros(250_000);

/// Phrases longer than this are split at their strongest boundary.
const LONGEST_PHRASE: Micros = Micros(9_000_000);

/// The least notes of a phrase split off, and of one that has an arch.
const PHRASE_NOTES: usize = 4;

/// The level of a phrase's start, peak and end, in dB.
const ARCH: (f64, f64, f64) = (-1.5, 2.0, -3.5);

/// Where in a phrase its peak lies, as a share of its time: at its highest
/// note, held to this.
const PEAK_AT: (f64, f64) = (0.4, 0.75);

/// The boost of a melody note an octave above its phrase's mean pitch,
/// in dB, and the most a note is raised or lowered so.
const HIGH_DB: f64 = 3.0;
const MOST_HIGH_DB: f64 = 2.0;

/// The boost of a melody note twice as long as its phrase's median, which
/// has to last longer, in dB, and the most a note is raised or lowered so.
const LONG_DB: f64 = 1.0;
const MOST_LONG_DB: f64 = 1.5;

/// The level of a phrase that repeats the one before, in dB: an echo.
const ECHO_DB: f64 = -2.5;

/// How far a note is raised or lowered at random at most, in dB.
const CHANCE_DB: f64 = 0.6;

/// The level of the lower hand under a melody, besides the levels of its
/// chords, in dB.
const LOWER_HAND_DB: f64 = -3.0;

/// The range of a note's change of level, in dB.
const RANGE_DB: (f64, f64) = (-8.0, 5.0);

/// How much later a note sounds that is struck half as fast as the melody
/// note it accompanies, and the latest: a slower key takes longer to throw
/// its hammer. Most of the 30 ms or so by which pianists' melodies lead
/// comes from that (Goebl 2001).
const LATE_PER_HALVING: f64 = 14_000.0;
const LATEST: Micros = Micros(25_000);

/// The steps in which a note's emphasis is chosen, so that a piece needs
/// few clips: at most nine to a key and seed.
const EMPHASIS_STEP: f64 = 0.25;

/// The longest the pedal is held, up to the next note.
const LONGEST_PEDAL: Micros = Micros(4_000_000);

/// How long before a repeat of its key a pedalled note stops at the
/// latest, or a quarter of the time between them, if less.
const REPEAT_GAP: Micros = Micros(50_000);

/// A note of a melody line: when it starts and is let go, and its key.
#[derive(Clone, Copy)]
pub(crate) struct LineNote {
    pub(crate) start: Micros,
    pub(crate) end: Micros,
    pub(crate) key: u8,
}

/// What a note is to the music around it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// Of the melody.
    Melody,
    /// Of a chord under the melody, in the same hand.
    Chord,
    /// Of the lower hand.
    Lower,
}

/// How a melody line is phrased.
pub(crate) struct Phrasing {
    line: Vec<LineNote>,
    phrases: Vec<Phrase>,
}

struct Phrase {
    /// Its first note and the one past its last, in the line.
    from: usize,
    to: usize,
    /// Where it peaks, as a share of the time from its first note's start
    /// to its last's; none of a phrase too short for an arch.
    peak: Option<f64>,
    mean_key: f64,
    median_length: f64,
    echo: bool,
}

impl Phrasing {
    /// Of `line`, one note after another in the order they start; a rest
    /// of `gap` ends a phrase.
    pub(crate) fn of(line: Vec<LineNote>, gap: Micros) -> Phrasing {
        let mut bounds = Vec::new();
        let mut from = 0;
        for i in 1..=line.len() {
            if i == line.len() || line[i].start.0 - line[i - 1].end.0 >= gap.0 {
                split(&line, from, i, &mut bounds);
                from = i;
            }
        }
        let mut phrases: Vec<Phrase> = Vec::new();
        for (from, to) in bounds {
            let echo = phrases
                .last()
                .is_some_and(|before| !before.echo && repeats(&line, before, from, to));
            phrases.push(phrase(&line, from, to, echo));
        }
        Phrasing { line, phrases }
    }

    /// The change of level in dB of a note of `part` from `start`, on
    /// `key` where it is of the melody, by `chance`, any number.
    pub(crate) fn level_db(&self, start: Micros, key: u8, part: Part, chance: u64) -> f64 {
        let mut db = CHANCE_DB * (2.0 * Random::new(chance as i64).next_double() - 1.0);
        if let Some(phrase) = self.phrase_at(start) {
            db += phrase.arch_db(&self.line, start);
            if phrase.echo {
                db += ECHO_DB;
            }
            if part == Part::Melody {
                let high = HIGH_DB * (f64::from(key) - phrase.mean_key) / 12.0;
                db += high.clamp(-MOST_HIGH_DB, MOST_HIGH_DB);
                if let Some(note) = self.line[phrase.from..phrase.to]
                    .iter()
                    .find(|n| n.start == start && n.key == key)
                {
                    let times = (note.end.0 - note.start.0) as f64 / phrase.median_length;
                    let long = LONG_DB * math::ln(times) / core::f64::consts::LN_2;
                    db += long.clamp(-MOST_LONG_DB, MOST_LONG_DB);
                }
            }
        }
        if part == Part::Lower {
            db += LOWER_HAND_DB;
        }
        db.clamp(RANGE_DB.0, RANGE_DB.1)
    }

    /// The last phrase that starts at `start` or before, else the first.
    fn phrase_at(&self, start: Micros) -> Option<&Phrase> {
        let after = self
            .phrases
            .partition_point(|p| self.line[p.from].start <= start);
        self.phrases.get(after.saturating_sub(1))
    }
}

impl Phrase {
    /// The level of the arch at `at`: rising to the peak and falling to the
    /// end by parabolas.
    fn arch_db(&self, line: &[LineNote], at: Micros) -> f64 {
        let Some(peak) = self.peak else {
            return 0.0;
        };
        let x = share(line, self.from, self.to, at);
        let (start, top, end) = ARCH;
        let (low, away) = if x < peak {
            (start, (peak - x) / peak)
        } else {
            (end, (x - peak) / (1.0 - peak))
        };
        top - (top - low) * away * away
    }
}

/// How far `at` lies into the notes `from..to` of `line`, 0 at the first
/// one's start, 1 at the last one's.
fn share(line: &[LineNote], from: usize, to: usize, at: Micros) -> f64 {
    let (first, last) = (line[from].start.0, line[to - 1].start.0);
    if last <= first {
        return 0.0;
    }
    ((at.0 - first) as f64 / (last - first) as f64).clamp(0.0, 1.0)
}

/// The notes `from..to` of `line` as a phrase.
fn phrase(line: &[LineNote], from: usize, to: usize, echo: bool) -> Phrase {
    let notes = &line[from..to];
    let highest = notes
        .iter()
        .fold(notes[0], |top, &n| if n.key > top.key { n } else { top });
    let mut lengths: Vec<i64> = notes.iter().map(|n| n.end.0 - n.start.0).collect();
    lengths.sort_unstable();
    Phrase {
        from,
        to,
        peak: (notes.len() >= PHRASE_NOTES)
            .then(|| share(line, from, to, highest.start).clamp(PEAK_AT.0, PEAK_AT.1)),
        mean_key: notes.iter().map(|n| f64::from(n.key)).sum::<f64>() / notes.len() as f64,
        median_length: lengths[lengths.len() / 2].max(1) as f64,
        echo,
    }
}

/// Whether the notes `from..to` of `line` are those of `before`, a phrase
/// long enough to be known again, in the same rhythm to 10 ms.
fn repeats(line: &[LineNote], before: &Phrase, from: usize, to: usize) -> bool {
    let (old, new) = (&line[before.from..before.to], &line[from..to]);
    old.len() >= PHRASE_NOTES
        && old.len() == new.len()
        && old.iter().zip(new).all(|(a, b)| {
            let (a_at, b_at) = (a.start.0 - old[0].start.0, b.start.0 - new[0].start.0);
            a.key == b.key && (a_at - b_at).abs() <= 10_000
        })
}

/// Adds to `bounds` the phrases of the notes `from..to` of `line`, split at
/// the strongest boundary as long as they last over [`LONGEST_PHRASE`],
/// one near the middle rather than one near an end.
fn split(line: &[LineNote], from: usize, to: usize, bounds: &mut Vec<(usize, usize)>) {
    let mut open = vec![(from, to)];
    while let Some((from, to)) = open.pop() {
        let lasts = line[to - 1].end.0 - line[from].start.0;
        if lasts <= LONGEST_PHRASE.0 || to - from < 2 * PHRASE_NOTES {
            bounds.push((from, to));
            continue;
        }
        let strengths = boundaries(&line[from..to]);
        let mut best = (0.0, from + (to - from) / 2);
        for at in from + PHRASE_NOTES..=to - PHRASE_NOTES {
            let x = share(line, from, to, line[at].start);
            let strength = strengths[at - from - 1] * x.min(1.0 - x);
            if strength > best.0 {
                best = (strength, at);
            }
        }
        // The later part first, so that the earlier is taken next.
        open.push((best.1, to));
        open.push((from, best.1));
    }
}

/// How strong a boundary lies between each of `notes` and the next, 0 to 1:
/// how much the step in pitch, the time between the starts and the rest
/// differ there from those before and after, each times its own size, at
/// weights of 1/4, 1/2 and 1/4 (Cambouropoulos 2001).
fn boundaries(notes: &[LineNote]) -> Vec<f64> {
    let profile = |of: &dyn Fn(&LineNote, &LineNote) -> f64| -> Vec<f64> {
        let x: Vec<f64> = notes.windows(2).map(|w| of(&w[0], &w[1])).collect();
        let change = |a: f64, b: f64| {
            if a + b > 0.0 {
                (a - b).abs() / (a + b)
            } else {
                0.0
            }
        };
        let strength: Vec<f64> = (0..x.len())
            .map(|i| {
                let before = if i > 0 { change(x[i - 1], x[i]) } else { 0.0 };
                let after = x.get(i + 1).map_or(0.0, |&next| change(x[i], next));
                x[i] * (before + after)
            })
            .collect();
        let most = strength.iter().fold(0.0f64, |a, &b| a.max(b));
        strength
            .iter()
            .map(|s| if most > 0.0 { s / most } else { 0.0 })
            .collect()
    };
    let pitch = profile(&|a, b| f64::from(a.key.abs_diff(b.key)));
    let time = profile(&|a, b| (b.start.0 - a.start.0) as f64);
    let rest = profile(&|a, b| (b.start.0 - a.end.0).max(0) as f64);
    (0..pitch.len())
        .map(|i| 0.25 * pitch[i] + 0.5 * time[i] + 0.25 * rest[i])
        .collect()
}

/// The emphasis of a note `db` louder than one struck at 0, -1 to 1 in steps
/// of [`EMPHASIS_STEP`]: the hammer as many times faster as the note is
/// louder, within the piano's range, on top of the note's `own`.
pub(crate) fn emphasis(db: f64, own: f64) -> f64 {
    let (end, sign) = if db < 0.0 {
        (piano::SLOWEST, -1.0)
    } else {
        (piano::FASTEST, 1.0)
    };
    let share = math::ln(from_db(db)) / math::ln(end);
    let sum = sign * share.min(1.0) + own;
    // Not -0.
    (sum.clamp(-1.0, 1.0) / EMPHASIS_STEP).round() * EMPHASIS_STEP + 0.0
}

/// How late a note `length` long of `emphasis` sounds under a melody note of
/// `lead` struck at the same time: at most a quarter of its length.
pub(crate) fn late(emphasis: f64, lead: f64, length: Micros) -> Micros {
    let speed = piano::hammer_speed;
    let halvings = math::ln(speed(lead) / speed(emphasis)) / core::f64::consts::LN_2;
    let late = Micros((LATE_PER_HALVING * halvings).round() as i64);
    late.clamp(Micros(0), LATEST).min(Micros(length.0 / 4))
}

/// Where each of `notes`, in order of their start, stops sounding under the
/// pedal, at its end or later. The pedal catches every note and is changed:
///
/// - where a new note would blur with one ringing on: a semitone or a whole
///   tone from it, or a semitone in another octave;
/// - where the bass moves: a new lowest note of another pitch class;
/// - after [`LONGEST_PEDAL`], at the next note;
/// - where all keys are up for `gap` or longer, as they go up: a written
///   rest stays silent, as does the end.
///
/// Notes up to `spread` apart are one chord.
pub(crate) fn pedalled(notes: &[LineNote], spread: Micros, gap: Micros) -> Vec<Micros> {
    let mut ends: Vec<Micros> = notes.iter().map(|n| n.end).collect();
    // The notes that sound on, by finger or pedal.
    let mut ringing: Vec<usize> = Vec::new();
    let mut pressed = Micros(0);
    let mut keys_up = Micros(0);
    let mut from = 0;
    while from < notes.len() {
        let at = notes[from].start;
        let to = from
            + notes[from..]
                .iter()
                .take_while(|n| n.start.0 - at.0 <= spread.0)
                .count();
        let new = &notes[from..to];
        if at.0 - keys_up.0 >= gap.0 {
            for i in ringing.drain(..) {
                ends[i] = ends[i].max(keys_up);
            }
        }
        ringing.retain(|&i| {
            let n = notes[i];
            let Some(again) = new.iter().find(|m| m.key == n.key) else {
                return true;
            };
            let apart = again.start.0 - n.start.0;
            let stops = Micros(again.start.0 - REPEAT_GAP.0.min(apart / 4));
            ends[i] = ends[i].max(stops);
            false
        });
        let up = |i: &usize| notes[*i].end <= at;
        let blurs = ringing.iter().filter(|i| up(i)).any(|&i| {
            new.iter().any(|m| {
                let apart = m.key.abs_diff(notes[i].key);
                apart <= 2 || matches!(apart % 12, 1 | 11)
            })
        });
        let bass = ringing.iter().map(|&i| notes[i].key).min();
        let lowest = new.iter().map(|n| n.key).min().unwrap_or(0);
        let moves = bass.is_some_and(|bass| lowest < bass && (bass - lowest) % 12 != 0);
        if blurs || moves || at.0 - pressed.0 >= LONGEST_PEDAL.0 {
            ringing.retain(|i| {
                if up(i) {
                    ends[*i] = ends[*i].max(at);
                }
                !up(i)
            });
            pressed = at;
        }
        ringing.extend(from..to);
        keys_up = new.iter().map(|n| n.end).fold(keys_up, Micros::max);
        from = to;
    }
    for i in ringing {
        ends[i] = ends[i].max(keys_up);
    }
    ends
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: Micros = PHRASE_GAP;

    /// Notes one after another of `keys` (0: a rest) and lengths in beats
    /// of `beat` ms.
    fn line(beat: f64, notes: &[(u8, f64)]) -> Vec<LineNote> {
        let mut at = 0.0;
        let time = |beats: f64| Micros((beats * beat * 1000.0).round() as i64);
        let mut line = Vec::new();
        for &(key, beats) in notes {
            if key > 0 {
                line.push(LineNote {
                    start: time(at),
                    end: time(at + beats),
                    key,
                });
            }
            at += beats;
        }
        line
    }

    fn starts(phrasing: &Phrasing) -> Vec<usize> {
        phrasing.phrases.iter().map(|p| p.from).collect()
    }

    const ODE: [(u8, f64); 15] = [
        (64, 1.0),
        (64, 1.0),
        (65, 1.0),
        (67, 1.0),
        (67, 1.0),
        (65, 1.0),
        (64, 1.0),
        (62, 1.0),
        (60, 1.0),
        (60, 1.0),
        (62, 1.0),
        (64, 1.0),
        (64, 1.5),
        (62, 0.5),
        (62, 2.0),
    ];

    /// Ode to Joy, its first line four times: each line a phrase, though no
    /// rest parts them, every second one an echo.
    #[test]
    fn finds_phrases_without_rests() {
        let notes = [ODE; 4].concat();
        let phrasing = Phrasing::of(line(476.0, &notes), GAP);
        assert_eq!(starts(&phrasing), [0, 15, 30, 45]);
        let echoes: Vec<bool> = phrasing.phrases.iter().map(|p| p.echo).collect();
        assert_eq!(echoes, [false, true, false, true]);
    }

    #[test]
    fn ends_phrases_at_rests() {
        let notes = [
            (60, 1.0),
            (62, 1.0),
            (0, 0.5),
            (64, 1.0),
            (0, 0.4),
            (65, 1.0),
        ];
        let phrasing = Phrasing::of(line(500.0, &notes), GAP);
        assert_eq!(starts(&phrasing), [0, 2]);
        assert!(phrasing.phrases.iter().all(|p| p.peak.is_none()));
        let none = Phrasing::of(Vec::new(), GAP);
        let alone = none.level_db(Micros(0), 60, Part::Melody, 3);
        assert!(alone.abs() <= CHANCE_DB);
    }

    /// A phrase grows to its highest note and falls away, whatever chance
    /// adds; the lower hand follows it from below.
    #[test]
    fn shapes_a_phrase_as_an_arch() {
        let notes = [60, 62, 64, 67, 64, 62, 60].map(|key| (key, 1.0));
        let line = line(500.0, &notes);
        let phrasing = Phrasing::of(line.clone(), GAP);
        let level = |i: usize, part| phrasing.level_db(line[i].start, line[i].key, part, 9);
        let melody: Vec<f64> = (0..7).map(|i| level(i, Part::Melody)).collect();
        assert!(melody[..4].windows(2).all(|w| w[0] < w[1]), "{melody:?}");
        assert!(melody[3..].windows(2).all(|w| w[0] > w[1]), "{melody:?}");
        for i in 0..7 {
            assert!(level(i, Part::Lower) < level(i, Part::Chord));
        }
    }

    #[test]
    fn strikes_harder_the_louder_in_few_steps() {
        assert_eq!(emphasis(0.0, 0.0).to_bits(), 0f64.to_bits());
        assert_eq!(emphasis(-0.9, 0.0).to_bits(), 0f64.to_bits());
        assert_eq!(emphasis(-48.0, 0.0), -1.0);
        assert_eq!(emphasis(f64::NEG_INFINITY, 0.0), -1.0);
        assert_eq!(emphasis(20.0, 0.0), 1.0);
        let mut steps: Vec<f64> = (-400..=400)
            .map(|db| emphasis(f64::from(db) / 10.0, 0.0))
            .collect();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]));
        steps.dedup();
        assert_eq!(steps.len(), 9);
        assert_eq!(emphasis(0.0, 0.5), 0.5);
        assert_eq!(emphasis(-20.0, 0.25), -0.75);
        assert_eq!(emphasis(6.1, 1.0), 1.0);
    }

    #[test]
    fn trails_a_louder_melody_a_little() {
        let long = Micros(500_000);
        assert_eq!(late(0.0, 0.0, long), Micros(0));
        assert_eq!(late(1.0, 0.0, long), Micros(0));
        assert_eq!(late(0.0, 1.0, long), Micros(14_000));
        assert_eq!(late(-1.0, 1.0, long), LATEST);
        assert_eq!(late(-1.0, 1.0, Micros(40_000)), Micros(10_000));
    }

    fn held(notes: &[(u8, i64, i64)]) -> Vec<i64> {
        let line: Vec<LineNote> = notes
            .iter()
            .map(|&(key, start, end)| LineNote {
                start: Micros(start * 1000),
                end: Micros(end * 1000),
                key,
            })
            .collect();
        let ends = pedalled(&line, Micros(30_000), GAP);
        ends.iter().map(|end| end.0 / 1000).collect()
    }

    /// A broken chord rings together, up to the bass of the next.
    #[test]
    fn holds_a_chord_until_the_bass_moves() {
        let notes = [
            (48, 0, 200),
            (55, 200, 400),
            (64, 400, 600),
            (53, 600, 800),
            (43, 800, 1000),
        ];
        // F3 is a tone below G3.
        assert_eq!(held(&notes), [600, 600, 600, 800, 1000]);
    }

    #[test]
    fn changes_for_a_step_and_not_for_a_finger_held() {
        // C5 to D5 over a C3 the finger holds.
        let notes = [(48, 0, 1000), (72, 0, 300), (74, 300, 600), (79, 600, 1000)];
        assert_eq!(held(&notes), [1000, 300, 1000, 1000]);
    }

    #[test]
    fn stops_before_a_repeat_and_in_rests() {
        let notes = [(60, 0, 200), (60, 400, 500), (67, 800, 1000)];
        assert_eq!(held(&notes), [350, 500, 1000]);
        // A short gap is bridged.
        let notes = [(60, 0, 200), (67, 400, 600)];
        assert_eq!(held(&notes), [600, 600]);
        // At last after 4 s.
        let notes = [(48, 0, 2000), (60, 2000, 4000), (67, 4000, 6000)];
        assert_eq!(held(&notes), [4000, 4000, 6000]);
    }
}
