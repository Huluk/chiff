//! Which ornaments a harpsichordist adds, and where.
//!
//! How often each comes where is fitted to what F. Couperin, J.-Ph. Rameau and
//! J. S. Bach wrote (`tuning/harpsichord-ornaments`, `harpsichord_tables.rs`): trills on
//! notes the tune comes down to, small notes and mordents on those it rises to. How each
//! is played, and that a phrase closes with a trill, is after C. P. E. Bach, *Versuch
//! über die wahre Art das Clavier zu spielen* I (1753), chapter II, and Couperin, *L'art
//! de toucher le clavecin* (`doc/dev/arranging.md`). The way through the tune is found as
//! for Quantz (`galant.rs`).

use crate::arrange::bars::Bars;
use crate::arrange::galant::{self, CHANCE, Heard, Kind, QUICK, Taste};
use crate::arrange::harmony::Harmony;
use crate::arrange::harpsichord_tables::BASS;
use crate::arrange::ornaments::{BAR, BEAT, LEAP_UP, Line, Ornamented, Place, STEP_DOWN};
use crate::{Micros, Ornament, Track};

/// How many beats a note is held at least for a long trill within a phrase.
const HELD: f64 = 1.9;

/// By how much a draw makes an ornament cheaper at most: so much that also what the
/// scores have on one note in a hundred comes.
const LUCK: f64 = 2.5;

/// How often composers wrote which ornament where, as logarithms of the odds against a
/// plain note, which add up.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// What an ornament costs at an amount, on top.
    pub prices: [(f64, f64); 5],
    /// Trills, of any length.
    pub trill: Odds,
    /// Small notes before the note, with a mordent after them or without.
    pub small_note: Odds,
    /// Mordents without a small note.
    pub mordent: Odds,
    /// On a note after one with an ornament.
    pub in_a_row: f64,
    /// After another of its kind, 1/e of it after eight seconds.
    pub again: f64,
}

/// The odds of one kind of ornament.
#[derive(Debug, Clone, PartialEq)]
pub struct Odds {
    /// By the way from the note before, a [`way`], as Rameau and Bach have it.
    pub from: [f64; WAYS],
    /// What Couperin has more, who wrote the most.
    pub rich: [f64; WAYS],
    /// By the way to the next note, a [`way`].
    pub to: [f64; WAYS],
    /// After a note at most two thirds as long.
    pub after_short: f64,
    /// In a slow piece.
    pub slow: f64,
    /// Where it leads into the last note of a phrase, as much as it does, 0 to 1.
    pub closes: f64,
}

/// How many [`way`]s there are.
pub const WAYS: usize = 7;

/// How a tune goes from one note to another so many semitones above: there is none, the
/// same, a step up, a step down, a third down, further up, further down.
pub fn way(semitones: Option<i16>) -> usize {
    match semitones {
        None => 0,
        Some(0) => 1,
        Some(1..=2) => 2,
        Some(-2..=-1) => 3,
        Some(-4..=-3) => 4,
        Some(3..) => 5,
        Some(_) => 6,
    }
}

impl Odds {
    /// `rich` is how near to Couperin, 0 to 1.
    fn cost(&self, note: &Heard, rich: f64) -> f64 {
        let when = |yes: bool, odds: f64| if yes { odds } else { 0.0 };
        let from = way((!note.first).then_some(note.from));
        let odds = self.from[from]
            + rich * self.rich[from]
            + self.to[way(note.to)]
            + when(note.after_short, self.after_short)
            + when(note.slow, self.slow)
            + self.closes * note.closes;
        -CHANCE * odds
    }
}

/// Ornaments for `melody` as often as `written` says, over a harmony whose chords are
/// heard with it or not.
pub(super) fn along<'a>(
    melody: &Line<'a>,
    track: &Track,
    bars: &Bars,
    amount: f64,
    harmony: (&Harmony, bool),
    written: &Written,
) -> Vec<(usize, Ornamented<'a>)> {
    // At a half as Rameau and Bach, at 1 as Couperin.
    let rich = (2.0 * amount - 1.0).max(0.0);
    let taste = Taste {
        prices: written.prices,
        found: &|kind, note| found(kind, note, written, rich),
        closing: 0.0,
        wears: -CHANCE * written.again,
        closed: -CHANCE * written.again,
        in_a_row: -CHANCE * written.in_a_row,
        luck: LUCK,
    };
    galant::along(melody, track, bars, amount, harmony, &taste)
}

fn found(kind: Kind, note: &Heard, written: &Written, rich: f64) -> Option<(f64, Ornament)> {
    let stands_out = note.length >= QUICK && note.on_beat;
    match kind {
        Kind::None => None,
        Kind::Trill => {
            let whole = (note.fits)(Ornament::ClosedTrill);
            let ornament = if whole {
                Ornament::ClosedTrill
            } else {
                Ornament::Trill
            };
            (note.closes > 0.0 && !note.first).then(|| (written.trill.cost(note, rich), ornament))
        }
        Kind::HalfTrill => {
            let ornament = match (note.from, note.to) {
                // Its last two notes lead up, not down.
                (_, Some(1..=2)) if note.beats >= HELD => Ornament::ClosedTrill,
                (-2..=-1, _) if note.beats < HELD => Ornament::ShortShake,
                _ => Ornament::Trill,
            };
            let fits = stands_out && note.closes == 0.0 && !note.first && !note.home && !note.last;
            fits.then(|| (written.trill.cost(note, rich), ornament))
        }
        Kind::Lean => {
            let ornament = match note.from {
                // Down a third it is the note between.
                -4..=-1 if !note.home => Ornament::LeanAbove,
                // From below it is the note before again.
                1..=2 if (note.fits)(Ornament::PortDeVoix) => Ornament::PortDeVoix,
                1..=2 => Ornament::LeanBelow,
                _ => return None,
            };
            let fits = stands_out && note.of_chord;
            fits.then(|| (written.small_note.cost(note, rich), ornament))
        }
        Kind::Mordent => {
            let down = (-4..=-1).contains(&note.from);
            let fits = stands_out && !down;
            fits.then(|| (written.mordent.cost(note, rich), Ornament::Mordent))
        }
        // The three wrote one among a thousand notes.
        Kind::Turn => None,
    }
}

/// The ornaments that may go on a note of a left hand's line, and how likely each is:
/// a mordent where it leaps up, a half trill where it steps down.
pub(super) fn bass(place: &Place, length: Micros, amount: f64) -> [(Ornament, f64); 3] {
    let stands_out = matches!(place.beat, BAR | BEAT) && length >= QUICK;
    let share = |from: usize, share: f64| {
        if stands_out && place.from == from {
            share * amount
        } else {
            0.0
        }
    };
    [
        (Ornament::Mordent, share(LEAP_UP, BASS.0)),
        (Ornament::ShortShake, share(STEP_DOWN, BASS.1)),
        (Ornament::Turn, 0.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::testing::{bars, in_key, melody, on};
    use crate::arrange::{Figure, Key, Mode, OrnamentStyle, left_hand, ornaments};
    use crate::{Event, Hand, Harpsichord, Instrument, Pitch, Track};

    /// A tune in C of four lines, the third and the fourth as the first two.
    const TUNE: [(u8, i64); 22] = [
        (67, 1),
        (69, 1),
        (71, 1),
        (72, 2),
        (71, 1),
        (69, 1),
        (67, 1),
        (65, 1),
        (64, 2),
        (62, 1),
        (64, 3),
        (67, 1),
        (72, 1),
        (71, 1),
        (69, 2),
        (74, 1),
        (72, 1),
        (71, 1),
        (69, 1),
        (71, 1),
        (74, 2),
        (72, 6),
    ];

    /// The tune over a moving bass, or alone, with the ornaments chosen for each seed.
    fn chosen(under: bool, amount: f64) -> (Track, Vec<Vec<(usize, Ornament)>>) {
        let bars = bars(9, 4);
        let track = on(
            Instrument::Harpsichord(Harpsichord::default()),
            melody(&TUNE),
        );
        let harmony = in_key(&track, &bars, Key::new(0, Mode::Major));
        let track = if under {
            left_hand(track, &bars, Figure::MovingBass, &harmony).unwrap()
        } else {
            track
        };
        let signs = (0..200).map(|seed| {
            let track = track.clone().seed(seed);
            ornaments(&track, &bars, OrnamentStyle::Harpsichord, amount, None)
        });
        let signs = signs.collect();
        (track, signs)
    }

    fn key(track: &Track, at: usize) -> i16 {
        match &track.events[at] {
            Event::Note(note) => match note.pitch {
                Pitch::Key(key) | Pitch::Exact { key, .. } => key.into(),
            },
            _ => panic!("not a note"),
        }
    }

    #[test]
    fn is_usual_on_the_harpsichord() {
        let harpsichord = Instrument::Harpsichord(Harpsichord::default());
        assert_eq!(
            OrnamentStyle::usual(&harpsichord),
            OrnamentStyle::Harpsichord
        );
    }

    /// Mordents and small notes from below on notes the tune rises to, trills on those it
    /// comes down to.
    #[test]
    fn puts_each_where_the_scores_do() {
        let (track, all) = chosen(true, 1.0);
        let mut found = std::collections::BTreeMap::new();
        let (mut mordents, mut trills) = ([0, 0], [0, 0]);
        for (at, sign) in all.iter().flatten().filter(|sign| sign.0 < TUNE.len()) {
            let from = at.checked_sub(1).map(|i| key(&track, *at) - key(&track, i));
            let down = usize::from(from < Some(0));
            match sign {
                Ornament::ShortShake => assert!(matches!(from, Some(-2..=-1)), "{at}"),
                Ornament::PortDeVoix => assert!(matches!(from, Some(1..=2)), "{at}"),
                Ornament::LeanBelow => assert!(matches!(from, Some(1..=2)), "{at}"),
                Ornament::LeanAbove => assert!(matches!(from, Some(-4..=-1)), "{at}"),
                Ornament::Mordent => {
                    assert!(!matches!(from, Some(-4..=-1)), "{at}");
                    mordents[down] += 1;
                }
                Ornament::ClosedTrill | Ornament::Trill => {}
                _ => panic!("{sign:?}"),
            }
            if matches!(
                sign,
                Ornament::ShortShake | Ornament::ClosedTrill | Ornament::Trill
            ) {
                trills[down] += 1;
            }
            *found.entry(format!("{sign:?}")).or_insert(0) += 1;
        }
        assert!(found.len() >= 6, "{found:?}");
        assert!(mordents[0] > 4 * mordents[1], "{mordents:?}");
        assert!(trills[1] > 4 * trills[0], "{trills:?}");
    }

    /// The bass gets mordents where it leaps up and half trills where it steps down.
    #[test]
    fn ornaments_the_bass() {
        let (track, all) = chosen(true, 1.0);
        let mut lower: Vec<_> = track.events.iter().enumerate().collect();
        lower.retain(|(_, event)| matches!(event, Event::Note(note) if note.hand == Hand::Lower));
        lower.sort_by_key(|(_, event)| match event {
            Event::Note(note) => note.start,
            _ => panic!("not a note"),
        });
        let mut count = 0;
        for (at, sign) in all.iter().flatten().filter(|sign| sign.0 >= TUNE.len()) {
            let i = lower.iter().position(|(place, _)| place == at).unwrap();
            match key(&track, *at) - key(&track, lower[i - 1].0) {
                3.. => assert_eq!(*sign, Ornament::Mordent),
                -2..=-1 => assert_eq!(*sign, Ornament::ShortShake),
                up => panic!("{sign:?} {up}"),
            }
            count += 1;
        }
        assert!(count > 100, "{count}");
    }

    /// More by amount, none at 0; no note is leaned on without its chord.
    #[test]
    fn adds_more_by_amount() {
        let count = |amount| {
            let (_, all) = chosen(false, amount);
            let leaned = [
                Ornament::LeanAbove,
                Ornament::LeanBelow,
                Ornament::PortDeVoix,
            ];
            let mut signs = all.iter().flatten();
            assert!(signs.all(|(_, sign)| !leaned.contains(sign)));
            all.iter().map(Vec::len).sum::<usize>() as f64 / (all.len() * TUNE.len()) as f64
        };
        let counts = [0.0, 0.25, 0.5, 0.75, 1.0].map(count);
        assert_eq!(counts[0], 0.0);
        assert!(
            counts.windows(2).all(|pair| pair[0] < pair[1]),
            "{counts:?}"
        );
        assert!((0.05..0.15).contains(&counts[2]), "{counts:?}");
        assert!((0.15..0.25).contains(&counts[4]), "{counts:?}");
    }
}
