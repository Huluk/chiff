//! How far the kinds of clarinet differ, against chance: the evidence for
//! playing the bass clarinet as a kind of its own and leaving the E♭ out.
//! Nothing here is fitted or written into chiff.

use crate::{COMPARED, NEAR, levels, rendered};
use chiff::ClarinetSound;
use chiff_tune::manifest::Manifest;
use chiff_tune::measure::held::{self, Held};
use chiff_tune::measure::scale::{Played, hz_of, scale};
use chiff_tune::{Error, Result, Workspace, cache};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// The manifest of the recordings compared but not fitted: the E♭
/// clarinet's.
pub const CORPUS: &str = "iowa-clarinet-kinds";

/// Labels are permuted among the notes of this many semitones.
const GROUP: u8 = 6;

/// How often they are permuted.
const PERMUTATIONS: usize = 9999;

/// The notes of each kind and dynamic.
type Notes = BTreeMap<(String, String), Vec<Played>>;

/// Two kinds set against each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Test {
    /// How far they lie apart.
    pub found: f64,
    /// How far on average with their labels permuted.
    pub chance: f64,
    /// How often permuted labels lie as far apart, the labels as they are
    /// counted in.
    pub p: f64,
}

/// SplitMix64, so that a comparison comes out the same each time.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            items.swap(i, j);
        }
    }
}

/// The notes of `a` and `b` at the keys both play, by groups of [`GROUP`]
/// semitones from the lowest: in each, those of `a`, then as many of `b`.
fn groups<'a>(a: &'a [Played], b: &'a [Played]) -> Vec<Vec<&'a Held>> {
    let find = |notes: &'a [Played], key| notes.iter().find(|p| p.key == key).map(|p| &p.held);
    let keys: BTreeSet<u8> = a.iter().map(|p| p.key).collect();
    let mut shared: BTreeMap<u8, Vec<(&Held, &Held)>> = BTreeMap::new();
    let mut lowest = None;
    for key in keys {
        if let (Some(x), Some(y)) = (find(a, key), find(b, key)) {
            let from = *lowest.get_or_insert(key);
            shared.entry((key - from) / GROUP).or_default().push((x, y));
        }
    }
    let of = |pairs: Vec<(&'a Held, &'a Held)>| {
        let (a, b): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
        [a, b].concat()
    };
    shared.into_values().map(of).collect()
}

/// `distance` between the halves of each group, averaged over the groups by
/// the weights it gives, against the same with the labels permuted.
fn permuted(
    mut groups: Vec<Vec<&Held>>,
    distance: impl Fn(&[&Held], &[&Held]) -> (f64, f64),
) -> Option<Test> {
    let apart = |groups: &[Vec<&Held>]| {
        let (mut sum, mut weights) = (0.0, 0.0);
        for group in groups {
            let (a, b) = group.split_at(group.len() / 2);
            let (value, weight) = distance(a, b);
            sum += value * weight;
            weights += weight;
        }
        (weights > 0.0).then(|| (sum / weights).abs())
    };
    let found = apart(&groups)?;
    let mut random = Random(1);
    let (mut sum, mut as_far) = (0.0, 1);
    for _ in 0..PERMUTATIONS {
        for group in &mut groups {
            random.shuffle(group);
        }
        let value = apart(&groups)?;
        sum += value;
        as_far += usize::from(value >= found - 1e-9);
    }
    Some(Test {
        found,
        chance: sum / PERMUTATIONS as f64,
        p: as_far as f64 / (PERMUTATIONS + 1) as f64,
    })
}

/// How far two rows of levels lie apart in dB per partial, over the first
/// `count` partials that stand above [`COMPARED`] in either, and how many
/// these are.
fn apart(a: &[f64], b: &[f64], count: usize) -> (f64, f64) {
    let pairs = a.iter().zip(b).take(count);
    let heard = pairs.filter(|(a, b)| a.max(**b) > COMPARED);
    let gaps: Vec<f64> = heard
        .map(|(a, b)| (a.max(COMPARED) - b.max(COMPARED)).abs())
        .collect();
    let mean = gaps.iter().sum::<f64>() / gaps.len().max(1) as f64;
    (mean, gaps.len() as f64)
}

/// The mean levels of the first `count` harmonics over `notes`, those not
/// found counted as [`COMPARED`]. Means, not the fit's medians: a median
/// jumps to one kind's level as soon as most labels are its own, so that
/// permuted labels lie as far apart as the true ones.
fn means(notes: &[&Held], count: usize) -> Vec<f64> {
    let level = |h: &Held, n: usize| h.levels[n].map_or(COMPARED, |l| l.max(COMPARED));
    let mean = |n| notes.iter().map(|h| level(h, n)).sum::<f64>() / notes.len() as f64;
    (0..count).map(mean).collect()
}

/// How far the harmonics of `a` and `b` lie apart at the same pitch, in dB
/// per partial; None where they share no key.
pub fn harmonics(a: &[Played], b: &[Played]) -> Option<Test> {
    permuted(groups(a, b), |a, b| {
        let both = a.iter().chain(b);
        let count = both.map(|h| h.levels.len()).min().unwrap_or(0);
        apart(&means(a, count), &means(b, count), count)
    })
}

/// How far the attacks of `a` and `b` lie apart at the same pitch, as the
/// natural logarithm of their ratio, and how many times as long as `b`'s
/// those of `a` are; None where they share no key.
pub fn attacks(a: &[Played], b: &[Played]) -> Option<(Test, f64)> {
    let mean = |notes: &[&Held]| {
        let rises = notes.iter().filter_map(|h| h.rise_ms);
        let logs: Vec<f64> = rises.map(|ms| ms.max(1.0).ln()).collect();
        (!logs.is_empty()).then(|| logs.iter().sum::<f64>() / logs.len() as f64)
    };
    let distance = |a: &[&Held], b: &[&Held]| match (mean(a), mean(b)) {
        (Some(x), Some(y)) => (x - y, a.len() as f64),
        _ => (0.0, 0.0),
    };
    let groups = groups(a, b);
    let (sum, weights) = groups.iter().fold((0.0, 0.0), |(sum, weights), group| {
        let (value, weight) = distance(&group[..group.len() / 2], &group[group.len() / 2..]);
        (sum + value * weight, weights + weight)
    });
    Some((permuted(groups, distance)?, (sum / weights).exp()))
}

/// How far each of `notes` in `keys` lies on average, in dB per partial,
/// from the other notes of its kind within two semitones, and from what
/// `other` measures at its key.
fn left_out(
    notes: &[Played],
    keys: std::ops::RangeInclusive<u8>,
    other: impl Fn(u8) -> Result<Held>,
) -> Result<(f64, f64)> {
    let (mut own, mut others, mut count) = (0.0, 0.0, 0.0);
    for note in notes.iter().filter(|p| keys.contains(&p.key)) {
        let near = notes
            .iter()
            .filter(|p| p.key != note.key && p.key.abs_diff(note.key) <= NEAR);
        let near: Vec<&Held> = near.map(|p| &p.held).collect();
        let partials = held::count(hz_of(note.key));
        let row = |held: &[&Held]| levels(held, partials);
        let played = row(&[&note.held]);
        own += apart(&played, &row(&near), partials).0;
        others += apart(&played, &row(&[&other(note.key)?]), partials).0;
        count += 1.0;
    }
    if count == 0.0 {
        return Err(Error::new(format!("no notes in {keys:?}")));
    }
    Ok((own / count, others / count))
}

/// The notes of `corpus`, by kind and dynamic, from the cache.
fn read(ws: &Workspace, corpus: &str, notes: &mut Notes) -> Result<()> {
    let manifest: Manifest = ws.manifest(corpus)?;
    for row in &manifest.rows {
        cache::verify(&ws.cache, &manifest, [row])?;
        let played = scale(&ws.cache.file(corpus, row), row)?;
        let kind = row.singer.clone().unwrap_or_default();
        let dynamic = row.note.split(' ').next().unwrap_or_default();
        let of = notes.entry((kind, dynamic.to_string())).or_default();
        of.extend(played);
    }
    Ok(())
}

/// The kinds of clarinet compared, as Markdown.
pub fn report(ws: &Workspace) -> Result<String> {
    let mut notes = Notes::new();
    read(ws, crate::CORPUS, &mut notes)?;
    read(ws, CORPUS, &mut notes)?;
    let of = |kind: &str, dynamic: &str| {
        let found = notes.get(&(kind.to_string(), dynamic.to_string()));
        found.ok_or_else(|| Error::new(format!("no notes of {kind} at {dynamic}")))
    };
    let mut text = String::from(
        "| kinds | dynamic | dB per partial | by chance | p | attack | p |\n|---|---|---|---|---|---|---|\n",
    );
    for (a, b, dynamic) in [
        ("bass", "b_flat", "mf"),
        ("e_flat", "b_flat", "mf"),
        ("e_flat", "b_flat", "ff"),
    ] {
        let (x, y) = (of(a, dynamic)?, of(b, dynamic)?);
        let none = || Error::new(format!("{a} and {b} share no key at {dynamic}"));
        let tone = harmonics(x, y).ok_or_else(none)?;
        let (attack, ratio) = attacks(x, y).ok_or_else(none)?;
        let _ = writeln!(
            text,
            "| {a} against {b} | {dynamic} | {:.1} | {:.1} | {:.4} | × {ratio:.2} | {:.4} |",
            tone.found, tone.chance, tone.p, attack.p
        );
    }
    text += "\n| kind | keys | own | blend |\n|---|---|---|---|\n";
    let blend = |key| Ok(rendered(ClarinetSound::Blend, key, 0.0)?.held);
    for (kind, name, keys) in [
        ("bass", "B2–G♯3", 47..=56),
        ("bass", "A3–G♯4", 57..=68),
        ("bass", "A4–A♯5", 69..=82),
        ("e_flat", "G3–F♯4", 55..=66),
        ("e_flat", "G4–C♯5", 67..=73),
        ("e_flat", "D5–B6", 74..=95),
    ] {
        let (own, other) = left_out(of(kind, "mf")?, keys, blend)?;
        let _ = writeln!(text, "| {kind} | {name} | {own:.1} | {other:.1} |");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scale whose second harmonic lies at `second` dB, wavering by 2 dB
    /// from note to note, and which rises in `rise` ms.
    fn scale(second: f64, rise: f64, seed: u64) -> Vec<Played> {
        let mut random = Random(seed);
        let mut waver = || (random.next() % 5) as f64 - 2.0;
        let keys = 60..84;
        keys.map(|key| Played {
            key,
            held: Held {
                hz: hz_of(key),
                levels: vec![Some(0.0), Some(second + waver()), Some(-20.0 + waver())],
                noise_db: -40.0,
                rise_ms: Some(rise * (1.0 + waver() / 20.0)),
                onsets_ms: vec![Some(0.0); 3],
            },
        })
        .collect()
    }

    #[test]
    fn a_kind_apart_is_told_from_chance() {
        let (a, b) = (scale(-10.0, 50.0, 1), scale(-25.0, 100.0, 2));
        let tone = harmonics(&a, &b).unwrap();
        assert!(tone.p < 0.001 && tone.found > tone.chance, "{tone:?}");
        let (attack, ratio) = attacks(&a, &b).unwrap();
        assert!(attack.p < 0.001, "{attack:?}");
        assert!((ratio - 0.5).abs() < 0.05, "{ratio}");
        assert_eq!(harmonics(&a, &b), Some(tone), "the same each time");
    }

    #[test]
    fn one_kind_twice_is_not() {
        let (a, b) = (scale(-10.0, 50.0, 1), scale(-10.0, 50.0, 2));
        let tone = harmonics(&a, &b).unwrap();
        assert!(tone.p > 0.05, "{tone:?}");
        assert!(attacks(&a, &b).unwrap().0.p > 0.05);
    }

    #[test]
    fn only_shared_keys_are_compared() {
        let a = scale(-10.0, 50.0, 1);
        let mut b = scale(-10.0, 50.0, 2);
        b.retain(|p| p.key >= 80);
        let found = groups(&a, &b);
        assert_eq!(found.iter().map(Vec::len).collect::<Vec<_>>(), [8]);
        b.clear();
        assert_eq!(harmonics(&a, &b), None);
    }

    #[test]
    fn a_note_left_out_lies_nearer_its_own_kind() {
        let (a, b) = (scale(-10.0, 50.0, 1), scale(-30.0, 50.0, 2));
        let other = |key: u8| Ok(b[usize::from(key) - 60].held.clone());
        let (own, others) = left_out(&a, 60..=83, other).unwrap();
        assert!(own < 2.0 && others > 5.0, "{own} {others}");
        assert!(left_out(&a, 20..=30, other).is_err());
    }
}
