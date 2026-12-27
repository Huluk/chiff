//! An inner voice that runs on under a melody, as in the chorale preludes of
//! Bach's Orgelbüchlein.
//!
//! There one motif of four notes to a note of the tune runs through a piece. Its
//! shapes, the distances from the tune and the ways on are counted from the altos
//! of ten preludes (see `CREDITS.md`). The motif that goes best with the whole
//! tune is taken, and returns wherever it fits.

use crate::arrange::hands::{Span, Strike};
use crate::arrange::harmony::{Key, Quality};
use crate::arrange::right_figures::{LOWEST, foreign, has};
use crate::arrange::right_hand::likeliest;

/// The shortest beat, in µs, whose half notes are halved again: a motif of four
/// notes then takes one beat, else two.
const SLOW_BEAT: i64 = 700_000;

/// The runs of the altos, in steps of the scale from each note to the next, and how
/// often each comes.
const RUNS: [([i8; 3], f64); 10] = [
    ([1, -1, -1], 17.0),
    ([2, -1, -1], 15.0),
    ([1, -1, 1], 12.0),
    ([-1, 1, 1], 9.0),
    ([-1, 1, -2], 8.0),
    ([-1, -1, 1], 7.0),
    ([2, 1, 1], 6.0),
    ([-1, -1, -1], 5.0),
    ([-2, 1, -3], 5.0),
    ([-2, -2, 2], 5.0),
];

/// How many of the runs may be the motif of a tune, and what its return gains.
const MOTIFS: usize = 8;
const MOTIF: f64 = 1.5;

/// How likely, as a logarithm, a beat has a run, two notes and one.
const RUN: f64 = -1.6;
const TWO: f64 = -1.8;
const ONE: f64 = -1.8;

/// How likely the voice lies 2 to 12 semitones under the tune on a beat, against
/// evenly; off it, by half.
const APART: [f64; 11] = [-2.3, 0.2, 0.1, 0.5, -0.9, 0.2, 0.5, 0.1, -1.6, -3.0, 0.0];

/// What a note out of the chord pays on a beat, where 88 of 100 are consonant, and
/// off it, where every other is; and one left by a leap.
const OUT_ON_BEAT: f64 = -2.5;
const OUT_OFF_BEAT: f64 = -0.2;
const LEFT_BY_LEAP: f64 = -3.0;

/// How likely the last note of a beat goes on to the next by a step, a third or
/// farther, and stays on its key, tied over.
const STEP: f64 = -0.4;
const THIRD: f64 = -1.4;
const FARTHER: f64 = -2.8;
const TIED: f64 = -1.0;

/// What going back and forth between two keys from beat to beat costs.
const SHAKE: f64 = -2.5;

/// What the same run on the same keys as in the beat before costs.
const SAME: f64 = -2.0;

/// What it pays to keep a fifth or an octave from the tune, and below B3, where the
/// left hand gets little room.
const PARALLEL: f64 = -2.0;
const LOW: (u8, f64) = (59, -1.5);

/// The most ways to play a beat that are followed on.
const WAYS: usize = 48;

/// A part of a beat.
struct Part {
    start: i64,
    end: i64,
    /// The lowest key of the tune in it.
    over: u8,
    on_beat: bool,
    /// Whether the tune strikes a note in it but on a beat.
    sung: bool,
}

/// Up to four parts that a motif takes.
struct Group {
    parts: Vec<Part>,
    chord: (u8, Quality),
    follows: bool,
    /// Under the last note of the tune the voice comes to rest.
    last: bool,
}

/// A way to play a group: the key struck in each part, if any.
#[derive(Clone)]
struct Way {
    keys: Vec<Option<u8>>,
    run: Option<usize>,
}

impl Way {
    fn first(&self) -> u8 {
        self.keys[0].unwrap_or_default()
    }

    fn last(&self) -> u8 {
        self.keys
            .iter()
            .rev()
            .flatten()
            .next()
            .copied()
            .unwrap_or_default()
    }
}

/// The notes of the voice under `struck`, each its start, its end and its key.
pub(super) fn play(
    struck: &[Strike],
    spans: &[Span],
    chords: &[(u8, Quality)],
    division: u8,
    tonality: Key,
) -> Vec<(i64, i64, u8)> {
    let groups = groups(struck, spans, chords, division);
    let ways: Vec<Vec<(Way, f64)>> = groups.iter().map(|g| ways(g, tonality)).collect();
    let gains = |way: &Way, motif: usize| if way.run == Some(motif) { MOTIF } else { 0.0 };
    let mut best: Option<(f64, Vec<Way>)> = None;
    for motif in 0..MOTIFS {
        let step = |i: usize, from: &Way, to: &Way| step(&groups, i, from, to);
        let options = |i: usize| {
            let ways = ways[i].iter();
            ways.map(|(way, likely)| (way.clone(), likely + gains(way, motif)))
                .collect()
        };
        let led = likeliest(groups.len(), options, step);
        let mut total = 0.0;
        for (i, way) in led.iter().enumerate() {
            let own = ways[i].iter().find(|(other, _)| other.keys == way.keys);
            total += own.map_or(0.0, |own| own.1) + gains(way, motif);
            if i > 0 {
                total += step(i, &led[i - 1], way);
            }
        }
        if best.as_ref().is_none_or(|best| total > best.0) {
            best = Some((total, led));
        }
    }
    let mut notes: Vec<(i64, i64, u8)> = Vec::new();
    for (group, way) in groups.iter().zip(best.map_or(Vec::new(), |best| best.1)) {
        for (at, (part, key)) in group.parts.iter().zip(&way.keys).enumerate() {
            // The key of the group before is held on, not struck again.
            let on = notes
                .last_mut()
                .filter(|last| last.1 == part.start && (at > 0 || group.follows));
            match (on, key) {
                (Some(last), None) => last.1 = part.end,
                (Some(last), &Some(key)) if at == 0 && last.2 == key => last.1 = part.end,
                (_, &Some(key)) => notes.push((part.start, part.end, key)),
                _ => {}
            }
        }
    }
    notes
}

fn groups(struck: &[Strike], spans: &[Span], chords: &[(u8, Quality)], division: u8) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let last = struck.iter().map(|n| n.start.0).max().unwrap_or_default();
    for (span, &chord) in spans.iter().zip(chords) {
        let lasts = span.end.0 - span.start.0;
        let beat = lasts / i64::from(span.beats);
        let of_beat = match i64::from(division.max(2)) {
            2 if beat >= SLOW_BEAT => 4,
            parts => parts,
        };
        let parts = i64::from(span.beats) * of_beat;
        let at = |part: i64| {
            span.start.0 + (i128::from(lasts) * i128::from(part) / i128::from(parts)) as i64
        };
        let near = beat / 16;
        let together = if of_beat == 2 { 4 } else { of_beat };
        let mut from = 0;
        while from < parts {
            let to = parts.min(from + together);
            let mut group = Group {
                parts: Vec::new(),
                chord,
                follows: false,
                last: at(to) > last,
            };
            for part in from..to {
                let (start, end) = (at(part), at(part + 1));
                let sounding = struck
                    .iter()
                    .filter(|n| n.start.0 < end - near && n.end.0 > start + near);
                let over = sounding.clone().map(|n| n.key).min();
                let begun = sounding.clone().any(|n| n.start.0 <= start + near);
                let until = sounding.map(|n| n.end.0).max();
                let (Some(over), true, Some(until)) = (over, begun, until) else {
                    break;
                };
                let on_beat = part % of_beat == 0;
                group.parts.push(Part {
                    start,
                    end: if until < end { until } else { end },
                    over,
                    on_beat,
                    sung: !on_beat
                        && struck
                            .iter()
                            .any(|n| (start - near..end - near).contains(&n.start.0)),
                });
                if until < end {
                    break;
                }
            }
            from = to;
            let Some(first) = group.parts.first() else {
                continue;
            };
            group.follows = groups
                .last()
                .and_then(|before| before.parts.last())
                .is_some_and(|part| part.end == first.start);
            groups.push(group);
        }
    }
    groups
}

/// The keys of the scale, with the notes of `chord` that are not of it in place of
/// their neighbours, and in minor both raised steps where it has the leading note.
fn ladder((root, quality): (u8, Quality), tonality: Key) -> Vec<u8> {
    let mut scale = tonality.scale();
    let class = |step: u8| usize::from((tonality.tonic % 12 + step) % 12);
    let of_chord = |class: usize| has(class as u8, (root, quality));
    let minor = scale[class(3)];
    for step in quality {
        let new = usize::from((root + step) % 12);
        if scale[new] {
            continue;
        }
        let (below, above) = ((new + 11) % 12, (new + 1) % 12);
        if scale[below] && !of_chord(below) {
            scale[below] = false;
        } else if scale[above] && !of_chord(above) {
            scale[above] = false;
        }
        scale[new] = true;
        if minor && new == class(11) && scale[class(8)] && !of_chord(class(8)) {
            scale[class(8)] = false;
            scale[class(9)] = true;
        }
    }
    (0..=127u8)
        .filter(|key| scale[usize::from(key % 12)])
        .collect()
}

/// The likeliest ways to play `group`, each by itself.
fn ways(group: &Group, tonality: Key) -> Vec<(Way, f64)> {
    let ladder = ladder(group.chord, tonality);
    let parts = &group.parts;
    let count = parts.len();
    // Steps of the scale from the first note, for each part.
    let mut shapes: Vec<(Vec<Option<i8>>, Option<usize>, f64)> = Vec::new();
    let one: Vec<Option<i8>> = (0..count).map(|i| (i == 0).then_some(0)).collect();
    shapes.push((one, None, if group.last { 0.0 } else { ONE }));
    if !group.last && count >= 2 {
        let half = if count == 2 { 1 } else { 2 };
        for step in [-2i8, -1, 1, 2] {
            let two = (0..count).map(|i| match i {
                0 => Some(0),
                i if i == half => Some(step),
                _ => None,
            });
            shapes.push((two.collect(), None, TWO));
        }
        let all: f64 = RUNS.iter().map(|run| run.1).sum();
        for (place, &(steps, often)) in RUNS.iter().enumerate() {
            let mut at = 0;
            let mut run = vec![Some(0)];
            for step in steps.into_iter().take(count - 1) {
                at += step;
                run.push(Some(at));
            }
            let likely = RUN + (often / all * RUNS.len() as f64).ln();
            shapes.push((run, Some(place), likely));
        }
    }
    let mut ways = Vec::new();
    for (place, &first) in ladder.iter().enumerate() {
        if first < LOWEST || first + 2 > parts[0].over || first + 12 < parts[0].over {
            continue;
        }
        for (shape, run, likely) in &shapes {
            let keys: Option<Vec<Option<u8>>> = shape
                .iter()
                .map(|step| match step {
                    None => Some(None),
                    Some(step) => {
                        let at = place.checked_add_signed(isize::from(*step))?;
                        ladder.get(at).map(|&key| Some(key))
                    }
                })
                .collect();
            let Some(keys) = keys else { continue };
            let way = Way { keys, run: *run };
            if let Some(fits) = fits(group, &way, tonality) {
                ways.push((way, likely + fits));
            }
        }
    }
    ways.sort_by(|a, b| b.1.total_cmp(&a.1));
    ways.truncate(WAYS);
    if ways.is_empty() {
        // No room: a rest.
        let rest = Way {
            keys: vec![None; count],
            run: None,
        };
        ways.push((rest, 0.0));
    }
    ways
}

/// How well the notes of `way` go with the tune and the chord of `group`; none if
/// one comes too near the tune or lies too low.
fn fits(group: &Group, way: &Way, tonality: Key) -> Option<f64> {
    let mut likely = 0.0;
    let mut sounding = way.first();
    let mut before = None;
    for (part, key) in group.parts.iter().zip(&way.keys) {
        sounding = key.unwrap_or(sounding);
        if sounding < LOWEST || sounding + 2 > part.over {
            return None;
        }
        let Some(key) = *key else { continue };
        let far = usize::from(part.over - key);
        let apart = APART.get(far - 2).copied().unwrap_or(-3.0);
        let out = !has(key, group.chord);
        likely += if part.on_beat { apart } else { 0.5 * apart };
        likely += match (out, part.on_beat) {
            (true, true) => OUT_ON_BEAT,
            (true, false) => OUT_OFF_BEAT,
            _ => 0.0,
        };
        likely += foreign(key, group.chord, tonality);
        if key < LOW.0 {
            likely += LOW.1;
        }
        // It runs where the tune does not.
        if part.sung {
            likely -= 1.5;
        }
        if let Some((from, true)) = before
            && key.abs_diff(from) > 2
        {
            likely += LEFT_BY_LEAP;
        }
        before = Some((key, out));
    }
    Some(likely)
}

/// How likely `to` is after `from`.
fn step(groups: &[Group], i: usize, from: &Way, to: &Way) -> f64 {
    if !groups[i].follows || from.keys[0].is_none() || to.keys[0].is_none() {
        return 0.0;
    }
    let (last, first) = (from.last(), to.first());
    let far = first.abs_diff(last);
    let mut likely = match far {
        0 => TIED,
        1 | 2 => STEP,
        3 | 4 => THIRD,
        _ => FARTHER,
    };
    let (before, now) = (&groups[i - 1], &groups[i]);
    if far > 2 && !has(last, before.chord) {
        likely += LEFT_BY_LEAP;
    }
    let was = before.parts[0].over - from.first();
    let is = now.parts[0].over - first;
    if was == is && matches!(is, 7 | 12) && from.first() != first {
        likely += PARALLEL;
    }
    if from.run.is_some() && from.keys == to.keys {
        likely += SAME;
    }
    let around: Vec<u8> = from
        .keys
        .iter()
        .chain(&to.keys)
        .flatten()
        .copied()
        .collect();
    let shakes = |keys: &[u8]| keys[0] == keys[2] && keys[1] == keys[3] && keys[2] == keys[4];
    if around.windows(5).any(shakes) {
        likely += SHAKE;
    }
    likely
}
