//! How a guitarist's left hand grips a chord, in standard tuning.

use crate::TuningTable;
use crate::arrange::harmony::{Chord, ChordKind};

/// The keys of the open strings: E2, A2, D3, G3, B3 and E4.
pub(super) const STRINGS: [u8; 6] = [40, 45, 50, 55, 59, 64];

/// The fret of each string, from the lowest on.
type Frets = [i8; 6];

/// A string not struck.
const X: i8 = i8::MIN;

/// A chord held on the strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Grip {
    /// The keys that sound, rising from the root or the chord's own bass.
    pub(super) keys: Vec<u8>,
    #[cfg(test)]
    frets: Frets,
    /// Whether a string below its lowest key is not struck.
    spare: bool,
    /// The lowest fret held, 0 for an open grip.
    position: i32,
    open: bool,
}

impl Grip {
    fn new(frets: Frets, shift: i8, open: bool) -> Grip {
        let mut keys = Vec::with_capacity(STRINGS.len());
        let mut lowest = None;
        for (string, fret) in STRINGS.into_iter().zip(frets) {
            if fret == X {
                continue;
            }
            let fret = fret + shift;
            keys.push(string.saturating_add_signed(fret));
            if fret > 0 {
                lowest = Some(lowest.map_or(fret, |lowest: i8| lowest.min(fret)));
            }
        }
        Grip {
            keys,
            #[cfg(test)]
            frets: frets.map(|fret| if fret == X { X } else { fret + shift }),
            spare: frets[0] == X,
            position: if open { 0 } else { lowest.unwrap_or(0).into() },
            open,
        }
    }

    /// The `count` highest strings.
    pub(super) fn highest(&self, count: usize) -> &[u8] {
        &self.keys[self.keys.len().saturating_sub(count)..]
    }

    /// The fifth of its lowest key, for a bass that alternates: below it, on the same
    /// fret of a string not struck, else within the grip. Its second key where it has
    /// no fifth.
    pub(super) fn fifth(&self) -> u8 {
        let bass = self.keys[0];
        let above = |steps| self.keys.iter().find(|&&key| (key - bass) % 12 == steps);
        match above(7) {
            Some(_) if self.spare => bass - 5,
            Some(&fifth) => fifth,
            None => *above(6).or(above(8)).or(self.keys.get(1)).unwrap_or(&bass),
        }
    }

    /// How well it is liked by itself, in hundredths: open, low on the neck and
    /// on many strings.
    fn liking(&self) -> i32 {
        let open = if self.open { 200 } else { 0 };
        open - 35 * self.position + 15 * self.keys.len() as i32
    }
}

/// What a fret of the way from one grip to the next costs.
const JUMP: i32 = 30;

/// Grips in the first frets that are no shape moved to the nut.
fn open_frets(chord: Chord) -> Option<Frets> {
    Some(match (chord.root % 12, chord.kind) {
        (0, ChordKind::Major) => [X, 3, 2, 0, 1, 0],
        (0, ChordKind::Seventh) => [X, 3, 2, 3, 1, 0],
        (0, ChordKind::MajorSeventh) => [X, 3, 2, 0, 0, 0],
        (4, ChordKind::Sixth) => [0, 2, 2, 1, 2, 0],
        (4, ChordKind::HalfDiminished) => [0, 1, 2, 0, 3, 0],
        (7, ChordKind::Major) => [3, 2, 0, 0, 0, 3],
        (7, ChordKind::Seventh) => [3, 2, 0, 0, 0, 1],
        (7, ChordKind::MajorSeventh) => [3, 2, 0, 0, 0, 2],
        (7, ChordKind::Sixth) => [3, 2, 0, 0, 0, 0],
        (9, ChordKind::MinorSixth) => [X, 0, 2, 2, 1, 2],
        (10, ChordKind::MinorSixth) => [X, 1, 3, 0, 2, 1],
        (11, ChordKind::Seventh) => [X, 2, 1, 2, 0, 2],
        (0, ChordKind::SuspendedSecond) => [X, 3, 0, 0, 3, 3],
        (7, ChordKind::SuspendedSecond) => [3, 0, 0, 0, 3, 3],
        (0, ChordKind::SuspendedFourth) => [X, 3, 3, 0, 1, 1],
        (7, ChordKind::SuspendedFourth) => [3, 3, 0, 0, 1, 3],
        (0, ChordKind::AddedNinth) => [X, 3, 2, 0, 3, 0],
        (4, ChordKind::AddedNinth) => [0, 2, 2, 1, 0, 2],
        (7, ChordKind::AddedNinth) => [3, 2, 0, 2, 0, 3],
        (9, ChordKind::AddedNinth) => [X, 0, 2, 4, 2, 0],
        (10, ChordKind::AddedNinth) => [X, 1, 0, 3, 1, 1],
        (0, ChordKind::Augmented) => [X, 3, 2, 1, 1, 0],
        (4, ChordKind::Augmented) => [0, 3, 2, 1, 1, 0],
        (7, ChordKind::Augmented) => [3, 2, 1, 0, 0, 3],
        (4, ChordKind::DiminishedSeventh) => [0, 1, 2, 0, 2, 0],
        (9, ChordKind::DiminishedSeventh) => [X, 0, 1, 2, 1, 2],
        (7, ChordKind::Ninth) => [3, 2, 0, 2, 0, 1],
        (9, ChordKind::Ninth) => [X, 0, 2, 4, 2, 3],
        (0, ChordKind::MajorNinth) => [X, 3, 2, 4, 3, 0],
        (4, ChordKind::MajorNinth) => [0, 2, 1, 1, 0, 2],
        (7, ChordKind::MajorNinth) => [3, 2, 0, 2, 0, 2],
        (9, ChordKind::MajorNinth) => [X, 0, 2, 4, 2, 4],
        _ => return None,
    })
}

/// A shape to move along the neck: its frets with the root on an open string,
/// that root, and the highest fret it is moved by.
type Shape = (Option<Frets>, u8, i8);

/// The shapes with the root on the E, the A and the D string. None where a chord
/// would need four fingers beside the barre. The flat fifths on the E string are the
/// jazz grip, with two strings not struck.
fn shapes(kind: ChordKind) -> [Shape; 3] {
    let (e, a, d) = match kind {
        ChordKind::Major => (
            Some([0, 2, 2, 1, 0, 0]),
            Some([X, 0, 2, 2, 2, 0]),
            [X, X, 0, 2, 3, 2],
        ),
        ChordKind::Minor => (
            Some([0, 2, 2, 0, 0, 0]),
            Some([X, 0, 2, 2, 1, 0]),
            [X, X, 0, 2, 3, 1],
        ),
        ChordKind::Seventh => (
            Some([0, 2, 0, 1, 0, 0]),
            Some([X, 0, 2, 0, 2, 0]),
            [X, X, 0, 2, 1, 2],
        ),
        ChordKind::MinorSeventh => (
            Some([0, 2, 0, 0, 0, 0]),
            Some([X, 0, 2, 0, 1, 0]),
            [X, X, 0, 2, 1, 1],
        ),
        ChordKind::MajorSeventh => (
            Some([0, 2, 1, 1, 0, 0]),
            Some([X, 0, 2, 1, 2, 0]),
            [X, X, 0, 2, 2, 2],
        ),
        ChordKind::Diminished => (
            Some([0, 1, 2, 0, X, X]),
            Some([X, 0, 1, 2, 1, X]),
            [X, X, 0, 1, 3, 1],
        ),
        ChordKind::Sixth => (None, Some([X, 0, 2, 2, 2, 2]), [X, X, 0, 2, 0, 2]),
        ChordKind::MinorSixth => (
            Some([0, 2, 2, 0, 2, 0]),
            Some([X, 0, -2, -1, -2, 0]),
            [X, X, 0, 2, 0, 1],
        ),
        ChordKind::HalfDiminished => (
            Some([0, X, 0, 0, -1, X]),
            Some([X, 0, 1, 0, 1, X]),
            [X, X, 0, 1, 1, 1],
        ),
        ChordKind::SeventhFlatFive => (
            Some([0, X, 0, 1, -1, X]),
            Some([X, 0, 1, 0, 2, X]),
            [X, X, 0, 1, 1, 2],
        ),
        ChordKind::SuspendedSecond => (None, Some([X, 0, 2, 2, 0, 0]), [X, X, 0, 2, 3, 0]),
        ChordKind::SuspendedFourth => (
            Some([0, 2, 2, 2, 0, 0]),
            Some([X, 0, 2, 2, 3, 0]),
            [X, X, 0, 2, 3, 3],
        ),
        ChordKind::AddedNinth => (None, Some([X, 0, -1, -3, 0, X]), [X, X, 0, -1, -2, 0]),
        ChordKind::Augmented => (
            Some([0, 3, 2, 1, 1, X]),
            Some([X, 0, 3, 2, 2, 1]),
            [X, X, 0, 3, 3, 2],
        ),
        ChordKind::DiminishedSeventh => (
            Some([0, X, -1, 0, -1, X]),
            Some([X, 0, 1, -1, 1, X]),
            [X, X, 0, 1, 0, 1],
        ),
        ChordKind::Ninth => (
            Some([0, 2, 0, 1, 0, 2]),
            Some([X, 0, -1, 0, 0, 0]),
            [X, X, 0, -1, 1, 0],
        ),
        ChordKind::MinorNinth => (
            Some([0, 2, 0, 0, 0, 2]),
            Some([X, 0, -2, 0, 0, 0]),
            [X, X, 0, -2, 1, 0],
        ),
        ChordKind::MajorNinth => (None, Some([X, 0, -1, 1, 0, X]), [X, X, 0, -1, 2, 0]),
    };
    // B with an added ninth lies nowhere lower.
    let highest = if kind == ChordKind::AddedNinth { 9 } else { 7 };
    [(e, 4, 8), (a, 9, 8), (Some(d), 2, highest)]
}

/// The grips of `chord` over its lowest note. There is always one.
fn grips(chord: Chord) -> Vec<Grip> {
    if chord.lowest() == chord.root % 12 {
        over_root(chord)
    } else {
        over_bass(chord)
    }
}

/// The frets a hand reaches from its first finger's on, the highest that finger goes
/// to over a bass, and the grips kept there.
const REACH: i8 = 3;
const HIGHEST: i8 = 9;
const KEPT: usize = 6;

/// How many fingers hold `frets`: the first lies across the strings above its own
/// where no open one is under it.
fn fingers(frets: &Frets) -> usize {
    let held = || frets.iter().filter(|&&fret| fret > 0);
    let Some(&lowest) = held().min() else {
        return 0;
    };
    let under = frets.iter().rev().take_while(|&&fret| fret != 0);
    let across = under.filter(|&&fret| fret == lowest).count();
    held().count() - across.saturating_sub(1)
}

/// The best grips of `chord` over a bass that is not its root, with every note of the
/// chord but a perfect fifth. Where no hand holds them all, as with some chords of five
/// notes over a sixth, the root is left out too, and last the ninth.
fn over_bass(chord: Chord) -> Vec<Grip> {
    let spared: [&[u8]; 3] = [&[7], &[0, 7], &[0, 2, 7]];
    let mut grips = spared.iter().map(|spared| held_over_bass(chord, spared));
    grips.find(|grips| !grips.is_empty()).unwrap_or_default()
}

/// The best grips over a bass among all a hand can hold: the bass and the strings next
/// to it, four at least, with the notes of the chord, those `spared` or not.
fn held_over_bass(chord: Chord, spared: &[u8]) -> Vec<Grip> {
    let above = |key: i8| (key as u8 + 12 - chord.root % 12) % 12;
    let steps: Vec<u8> = chord.kind.steps().collect();
    let open = STRINGS.map(|key| key as i8);
    let mut found: Vec<(i32, Frets)> = Vec::new();
    for position in 1..=HIGHEST {
        let frets = || core::iter::once(0).chain(position..=position + REACH);
        for bass in 0..3 {
            let mut held: Vec<Frets> = frets()
                .filter(|fret| (open[bass] + fret) as u8 % 12 == chord.lowest())
                .map(|fret| core::array::from_fn(|string| if string == bass { fret } else { X }))
                .collect();
            for string in bass + 1..STRINGS.len() {
                let on = frets().filter(|fret| steps.contains(&above(open[string] + fret)));
                let on: Vec<i8> = on.collect();
                let longer = |held: &Frets| {
                    let rises = open[string - 1] + held[string - 1];
                    let held = *held;
                    let on = on.clone().into_iter();
                    on.filter(move |fret| open[string] + fret > rises)
                        .map(move |fret| {
                            let mut longer = held;
                            longer[string] = fret;
                            longer
                        })
                };
                held = held.iter().flat_map(longer).collect();
                if string < bass + 3 {
                    continue;
                }
                let whole = held.iter().filter(|held| {
                    let heard = |step: &u8| {
                        let mut played = held.iter().zip(open).filter(|(fret, _)| **fret != X);
                        spared.contains(step)
                            || played.any(|(fret, open)| above(open + fret) == *step)
                    };
                    fingers(held) <= 4 && steps.iter().all(heard)
                });
                found.extend(whole.map(|held| (ease(held), *held)));
            }
        }
    }
    // Each is found from every place that reaches it.
    found.sort_by_key(|&(ease, frets)| (-ease, frets));
    found.dedup();
    found.truncate(KEPT);
    let grip = |&(_, frets): &(i32, Frets)| Grip::new(frets, 0, is_open(&frets));
    found.iter().map(grip).collect()
}

/// Whether `frets` are an open grip: an open string sounds beside the first four frets.
fn is_open(frets: &Frets) -> bool {
    frets.contains(&0) && frets.iter().all(|&fret| fret <= 4)
}

/// How well `frets` are liked over a bass: as [`Grip::liking`] says, and less for each
/// finger and each fret.
fn ease(frets: &Frets) -> i32 {
    let held: i32 = frets.iter().map(|&fret| i32::from(fret.max(0))).sum();
    Grip::new(*frets, 0, is_open(frets)).liking() - 5 * fingers(frets) as i32 - 3 * held
}

/// The grips of `chord` over its root, of those with the same keys the lowest on
/// the neck. There is always one.
fn over_root(chord: Chord) -> Vec<Grip> {
    let mut grips: Vec<Grip> = Vec::new();
    let mut add = |grip: Grip| match grips.iter_mut().find(|kept| kept.keys == grip.keys) {
        Some(kept) if grip.position < kept.position => *kept = grip,
        Some(_) => {}
        None => grips.push(grip),
    };
    if let Some(frets) = open_frets(chord) {
        add(Grip::new(frets, 0, true));
    }
    let mut lowest: Option<(Frets, i8)> = None;
    for (frets, root, highest) in shapes(chord.kind) {
        let Some(frets) = frets else {
            continue;
        };
        let mut shift = ((chord.root % 12 + 12 - root) % 12) as i8;
        // An octave up where the shape reaches below the nut.
        if frets.iter().any(|&fret| fret != X && fret + shift < 0) {
            shift += 12;
        }
        if shift <= highest {
            add(Grip::new(frets, shift, shift == 0));
        }
        if lowest.is_none_or(|lowest| shift < lowest.1) {
            lowest = Some((frets, shift));
        }
    }
    if let (true, Some((frets, shift))) = (grips.is_empty(), lowest) {
        grips.push(Grip::new(frets, shift, false));
    }
    grips
}

/// A grip for each of `chords`: open and low ones, with little way from one to the
/// next, the first of equals.
pub(super) fn gripped(chords: &[Chord]) -> Vec<Grip> {
    let mut choices: Vec<Vec<Grip>> = chords.iter().map(|&chord| grips(chord)).collect();
    // How well the best way to each grip is liked, and the grip before it there.
    let mut ways: Vec<Vec<(i32, usize)>> = Vec::with_capacity(choices.len());
    for (i, grips) in choices.iter().enumerate() {
        let way = grips.iter().map(|grip| {
            let Some(before) = i.checked_sub(1) else {
                return (grip.liking(), 0);
            };
            let mut best = (i32::MIN, 0);
            for (from, (kept, way)) in choices[before].iter().zip(&ways[before]).enumerate() {
                let liked = way.0 - JUMP * (kept.position - grip.position).abs();
                if liked > best.0 {
                    best = (liked, from);
                }
            }
            (best.0 + grip.liking(), best.1)
        });
        let way = way.collect();
        ways.push(way);
    }
    let mut at = 0;
    for (i, way) in ways.last().into_iter().flatten().enumerate() {
        if way.0 > ways[ways.len() - 1][at].0 {
            at = i;
        }
    }
    let mut path = Vec::with_capacity(choices.len());
    for (grips, ways) in choices.iter_mut().zip(&ways).rev() {
        path.push(grips.swap_remove(at));
        at = ways[at].1;
    }
    path.reverse();
    path
}

/// Whether `tuning` is equal temperament.
pub(super) fn is_equal(tuning: &TuningTable) -> bool {
    (60..72).all(|key| cents(tuning, key).is_some_and(|cents| cents.abs() < 0.01))
}

fn cents(tuning: &TuningTable, key: u8) -> Option<f64> {
    tuning.cents(key, 440.0).ok()
}

/// A pure fifth, in cents above that of equal temperament.
const PURE_FIFTH: f64 = 1.955;

/// How far from pure a fifth may be, in cents, to be struck with its root:
/// that of quarter-comma meantone, 5.4 cents narrow, may, the sour one of just
/// intonation, 21.5 cents narrow, may not.
const FIFTH_OFF: f64 = 10.0;

/// The two of `keys`, a grip's, that sound clean in a `tuning` other than equal
/// temperament: the lowest and the lowest fifth above it where that is nearly pure, else
/// the lowest third; over another bass than the root, where there may be neither, the
/// lowest fourth where that is, or the lowest sixth. The bass alone where none is.
pub(super) fn two_strings(keys: &[u8], tuning: &TuningTable) -> Vec<u8> {
    let Some(&root) = keys.first() else {
        return Vec::new();
    };
    let lowest = |steps: &[u8]| {
        let above = |key: &&u8| steps.contains(&((*key - root) % 12));
        keys[1..].iter().find(above).copied()
    };
    let pure = |just: f64| {
        move |other: &u8| {
            let (Some(low), Some(high)) = (cents(tuning, root), cents(tuning, *other)) else {
                return false;
            };
            (high - low - just).abs() <= FIFTH_OFF
        }
    };
    let other = lowest(&[7])
        .filter(pure(PURE_FIFTH))
        .or_else(|| lowest(&[3, 4]))
        .or_else(|| lowest(&[5]).filter(pure(-PURE_FIFTH)))
        .or_else(|| lowest(&[8, 9]));
    [root].into_iter().chain(other).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Just intonation from C: a fifth D to A 21.5 cents narrow.
    const JUST: [f64; 12] = [
        0.0, 11.7, 3.9, 15.6, -13.7, -2.0, -9.8, 2.0, 13.7, -15.6, 17.6, -11.7,
    ];

    /// Every note of the chord but a perfect fifth sounds, over the root, and no other.
    #[test]
    fn grips_every_chord() {
        for root in 0..12 {
            for kind in ChordKind::ALL {
                let chord = Chord::new(root, kind);
                let steps: Vec<u8> = kind.steps().collect();
                let all = grips(chord);
                assert!(!all.is_empty(), "{chord:?}");
                for Grip { keys, position, .. } in all {
                    assert!(
                        keys.len() >= 4 && keys.is_sorted_by(|a, b| a < b),
                        "{keys:?}"
                    );
                    assert_eq!(keys[0] % 12, root, "{chord:?} {keys:?}");
                    assert!((0..=9).contains(&position), "{chord:?} {position}");
                    let heard: Vec<u8> = keys.iter().map(|key| (key + 12 - root) % 12).collect();
                    assert!(
                        heard.iter().all(|step| steps.contains(step)),
                        "{chord:?} {keys:?}"
                    );
                    let missing = steps.iter().filter(|step| !heard.contains(step));
                    assert!(
                        missing.into_iter().all(|&step| step == 7),
                        "{chord:?} {keys:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn grips_open_chords_where_it_can() {
        let chords = [
            Chord::new(0, ChordKind::Major),
            Chord::new(9, ChordKind::Minor),
            Chord::new(2, ChordKind::Minor),
            Chord::new(7, ChordKind::Seventh),
        ];
        let path = gripped(&chords);
        assert!(path.iter().all(|grip| grip.open), "{path:?}");
        assert_eq!(path[0].keys, [48, 52, 55, 60, 64]);
        for (root, kind) in [
            (4, ChordKind::Sixth),
            (7, ChordKind::Sixth),
            (9, ChordKind::MinorSixth),
            (4, ChordKind::HalfDiminished),
            (2, ChordKind::HalfDiminished),
            (2, ChordKind::SeventhFlatFive),
        ] {
            assert!(
                gripped(&[Chord::new(root, kind)])[0].open,
                "{root} {kind:?}"
            );
        }
    }

    /// The chords of songbooks, as they are gripped there.
    #[test]
    fn grips_chords_over_other_basses() {
        for (chord, bass, keys) in [
            // D/F♯, G/B, C/G, C/E and F/C.
            (
                Chord::new(2, ChordKind::Major),
                6,
                &[42, 45, 50, 57, 62, 66][..],
            ),
            (Chord::new(7, ChordKind::Major), 11, &[47, 50, 55, 59, 67]),
            (
                Chord::new(0, ChordKind::Major),
                7,
                &[43, 48, 52, 55, 60, 64],
            ),
            (
                Chord::new(0, ChordKind::Major),
                4,
                &[40, 48, 52, 55, 60, 64],
            ),
            (Chord::new(5, ChordKind::Major), 0, &[48, 53, 57, 60, 65]),
            // Am/G and C/B, whose bass is no note of the chord.
            (
                Chord::new(9, ChordKind::Minor),
                7,
                &[43, 45, 52, 57, 60, 64],
            ),
            (Chord::new(0, ChordKind::Major), 11, &[47, 52, 55, 60, 64]),
        ] {
            assert_eq!(gripped(&[chord.bass(bass)])[0].keys, keys, "{chord:?}");
            assert_eq!(gripped(&[chord.bass(bass + 12)])[0].keys, keys);
        }
        let c = Chord::new(0, ChordKind::Major);
        assert_eq!(gripped(&[c.bass(12)]), gripped(&[c]));
    }

    #[test]
    fn grips_every_chord_over_every_bass() {
        for chord in every_chord() {
            for bass in (0..12).filter(|&bass| bass != chord.root) {
                let steps: Vec<u8> = chord.kind.steps().collect();
                let grips = grips(chord.bass(bass));
                assert!(!grips.is_empty(), "{chord:?} over {bass}");
                for Grip { keys, .. } in grips {
                    assert!(keys.len() >= 4 && keys.is_sorted_by(|a, b| a < b));
                    assert_eq!(keys[0] % 12, bass);
                    let above = |key: &u8| (key + 12 - chord.root) % 12;
                    let heard: Vec<u8> = keys.iter().map(above).collect();
                    assert!(heard[1..].iter().all(|step| steps.contains(step)));
                    let spared = |step| step == 7 || matches!(step, 0 | 2) && steps.len() > 3;
                    let missing = steps.iter().filter(|step| !heard.contains(step));
                    assert!(missing.into_iter().all(|&step| spared(step)), "{chord:?}");
                }
            }
        }
    }

    /// chiff's guitar finds the strings each chord is held on by its keys alone.
    #[test]
    fn sounds_on_the_strings_gripped() {
        let basses = (0..12).flat_map(|bass| {
            [ChordKind::Major, ChordKind::Minor, ChordKind::Seventh]
                .iter()
                .flat_map(move |&kind| (0..12).map(move |root| Chord::new(root, kind).bass(bass)))
        });
        for chord in every_chord().chain(basses) {
            let Grip { keys, frets, .. } = &gripped(&[chord])[0];
            let held: Vec<usize> = (0..6).filter(|&string| frets[string] != X).collect();
            let on = crate::instrument::guitar::guitar_strings(keys);
            assert_eq!(on, held, "{chord:?}");
        }
    }

    fn every_chord() -> impl Iterator<Item = Chord> {
        (0..12).flat_map(|root| ChordKind::ALL.map(|kind| Chord::new(root, kind)))
    }

    #[test]
    fn stays_low_on_the_neck() {
        let flat = [
            Chord::new(10, ChordKind::Major),
            Chord::new(3, ChordKind::Major),
            Chord::new(5, ChordKind::Seventh),
            Chord::new(10, ChordKind::Major),
        ];
        assert!(gripped(&flat).iter().all(|grip| grip.position <= 6));
        let positions = |root| {
            let grips = grips(Chord::new(root, ChordKind::MinorSixth));
            grips.iter().map(|grip| grip.position).collect::<Vec<_>>()
        };
        // The lowest first fret of each chord's grips.
        let lowest = |root| positions(root).into_iter().min().unwrap();
        assert!((0..12).all(|root| lowest(root) <= 4));
        assert!(gripped(&[]).is_empty());
    }

    #[test]
    fn strikes_two_strings_that_sound_clean() {
        let just = TuningTable::twelve(JUST);
        // Quarter-comma meantone, each fifth 5.4 cents narrow.
        let meantone = TuningTable::twelve(std::array::from_fn(|class| {
            let fifths = (class as i32 * 7 + 3).rem_euclid(12) - 3;
            -3.42 * f64::from(fifths)
        }));
        let c = [48, 52, 55, 60, 64];
        let d = [50, 57, 62, 66];
        assert_eq!(two_strings(&c, &just), [48, 55]);
        assert_eq!(two_strings(&d, &just), [50, 66]);
        assert_eq!(two_strings(&c, &meantone), [48, 55]);
        // C/G and C/B.
        assert_eq!(two_strings(&[43, 48, 52, 55, 60, 64], &just), [43, 48]);
        assert_eq!(two_strings(&[47, 52, 55, 60, 64], &just), [47, 52]);
        assert!(!is_equal(&just) && !is_equal(&meantone));
        assert!(is_equal(&TuningTable::equal()) && is_equal(&TuningTable::twelve([0.0; 12])));
    }
}
