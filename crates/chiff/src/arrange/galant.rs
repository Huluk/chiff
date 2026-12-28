//! Which ornaments a player of the middle of the 18th century adds, and where.
//!
//! After J. J. Quantz, *Versuch einer Anweisung die Flöte traversiere zu
//! spielen* (1752), chapters VIII, IX and XIV (`doc/dev/arranging.md`): a phrase
//! closes with a trill and its two last notes; a long note after a short one is
//! leaned on, from the side the tune comes from, where it is of the chord; the
//! small graces take the place of that, a half trill coming down, a mordent and
//! a turn coming up, a mordent after a leap; and no more than spice in a dish.
//! As in `harp.rs` each has a cost on each note and one after another, and the
//! cheapest way through the whole tune is played. The costs are by judgement.
//!
//! What a note sounds like in its tune and the way through are the same for a
//! harpsichordist, whose [`Taste`] is in `harpsichord.rs`.

use crate::arrange::bars::Bars;
use crate::arrange::form::{Again, closes_by_step, endings, repeats};
use crate::arrange::harmony::Harmony;
use crate::arrange::ornaments::{BAR, BEAT, Line, Ornamented, Place, places};
use crate::arrange::path::cheapest;
use crate::plan::ornaments::fits_ornament;
use crate::plan::rules::{key_of, sound_seed};
use crate::random::Random;
use crate::{Micros, Ornament, Track, TrackNote};

/// The shortest note with a small grace.
pub(super) const QUICK: Micros = Micros(300_000);

/// A beat from which a piece is slow: the pulse Quantz counts by, 80 a minute.
const PULSE: f64 = 750_000.0;

/// How much slow pieces take to leaning, tender and sad, and quick ones to the
/// small graces, which are gay.
const MOOD: f64 = 0.4;

/// How much the note after must sound like an ending for a closing trill.
const ENDS: f64 = 0.4;

/// What each costs more the first time of a tune that comes again, and as it
/// comes for the second time, the third and the fourth: a little, more, and
/// then again hardly any.
const FIRST: f64 = 0.15;
const AGAIN: [f64; 3] = [-0.35, -0.6, 0.8];

/// What it costs to play the one of the time before.
const AS_BEFORE: f64 = 1.0;

/// How long an ornament is remembered, to 1/e, in µs.
const REMEMBERED: f64 = 8_000_000.0;

/// How far the seed moves a cost: this many times a draw from an extreme value
/// distribution.
pub(super) const CHANCE: f64 = 0.45;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    None,
    Trill,
    Lean,
    HalfTrill,
    Mordent,
    Turn,
}

const KINDS: [Kind; 5] = [
    Kind::Trill,
    Kind::Lean,
    Kind::HalfTrill,
    Kind::Mordent,
    Kind::Turn,
];

/// What a kind costs on a note and how it is played; none where it has no place.
type Found<'a> = dyn Fn(Kind, &Heard) -> Option<(f64, Ornament)> + 'a;

/// What a player likes to play where.
pub(super) struct Taste<'a> {
    /// What an ornament costs at an amount: at 0 more than any place is worth.
    pub(super) prices: [(f64, f64); 5],
    pub(super) found: &'a Found<'a>,
    /// What it costs to leave out a closing trill where one is wanted.
    pub(super) closing: f64,
    /// What one costs more just after another of its kind, and a closing trill.
    pub(super) wears: f64,
    pub(super) closed: f64,
    /// What one costs right after another.
    pub(super) in_a_row: f64,
    /// By how much a draw makes one cheaper at most ([`CHANCE`]).
    pub(super) luck: f64,
}

/// A note as it is heard in its tune.
pub(super) struct Heard<'a> {
    pub(super) length: Micros,
    /// The same in beats.
    pub(super) beats: f64,
    pub(super) on_beat: bool,
    /// The semitones from the note before, 0 for the first.
    pub(super) from: i16,
    /// Those to the next one.
    pub(super) to: Option<i16>,
    pub(super) first: bool,
    pub(super) last: bool,
    /// Whether a beat is slow ([`PULSE`]).
    pub(super) slow: bool,
    /// Whether the note before is at most two thirds as long.
    pub(super) after_short: bool,
    /// Whether it is of a chord heard with it: bare, one leaned on is a wrong note.
    pub(super) of_chord: bool,
    /// Whether the tune comes home on it.
    pub(super) home: bool,
    /// How much it leads by step into such a one; 0 where that is little.
    pub(super) closes: f64,
    /// Whether an ornament fits its length.
    pub(super) fits: &'a dyn Fn(Ornament) -> bool,
}

/// The taste of Quantz.
pub(super) const QUANTZ: Taste<'static> = Taste {
    prices: [
        (0.0, 6.0),
        (0.25, 1.1),
        (0.5, 0.2),
        (0.75, -0.3),
        (1.0, -1.1),
    ],
    found: &quantz,
    closing: 2.2,
    wears: 0.9,
    closed: 0.6,
    in_a_row: 2.5,
    luck: 1.1,
};

fn quantz(kind: Kind, note: &Heard) -> Option<(f64, Ornament)> {
    let from = note.from;
    let slow = if note.slow { MOOD } else { -MOOD };
    // A small grace is for a note that stands out.
    let small = note.length >= QUICK && !note.last && note.on_beat;
    match kind {
        Kind::None => None,
        Kind::Trill => closing_trill(note),
        Kind::Lean => {
            // It puts off the note with the one before it.
            let ornament = match from {
                -4..=-1 => Ornament::LeanAbove,
                1..=2 => Ornament::LeanBelow,
                _ => return None,
            };
            // Nor may it put off the tune's coming home.
            let may_wait = note.of_chord && !note.home;
            let fits = may_wait && note.after_short && note.on_beat;
            (fits && note.length >= QUICK).then_some((-0.9 - slow, ornament))
        }
        Kind::HalfTrill => {
            let down = (-4..=-1).contains(&from);
            (small && down).then_some((0.3 + slow, Ornament::ShortShake))
        }
        Kind::Mordent => {
            let cost = match from {
                1..=2 => 0.3,
                ..=-5 | 3.. => 0.5,
                _ => return None,
            };
            small.then_some((cost + slow, Ornament::Mordent))
        }
        Kind::Turn => {
            let up = (0..=2).contains(&from) && !note.first;
            (small && up).then_some((0.6, Ornament::Turn))
        }
    }
}

/// A trill where a phrase closes, whole where the note is long enough.
fn closing_trill(note: &Heard) -> Option<(f64, Ornament)> {
    let closes = note.closes;
    if (note.fits)(Ornament::ClosedTrill) {
        (closes > 0.0).then_some((-1.2 * closes, Ornament::ClosedTrill))
    } else {
        (closes > 0.0 && note.from != 0).then_some((0.3 - 1.4 * closes, Ornament::Trill))
    }
}

/// What was played on the way to a note.
#[derive(Clone, Copy)]
struct Memory {
    last: Kind,
    /// How well each kind is remembered, by its place in [`Kind`], as of the
    /// time of the last ornament.
    worn: [f64; KINDS.len() + 1],
    since: Micros,
}

impl Default for Memory {
    fn default() -> Memory {
        Memory {
            last: Kind::None,
            worn: [0.0; KINDS.len() + 1],
            since: Micros(0),
        }
    }
}

impl Memory {
    /// What `next` costs at `start` after it, beside its own cost, and what is
    /// remembered then.
    fn then(&self, next: Kind, start: Micros, taste: &Taste) -> (f64, Memory) {
        let mut memory = Memory {
            last: next,
            ..*self
        };
        if next == Kind::None {
            return (0.0, memory);
        }
        let passed = start.0.saturating_sub(self.since.0) as f64;
        let left = (-passed / REMEMBERED).exp();
        memory.worn.iter_mut().for_each(|worn| *worn *= left);
        memory.since = start;
        let worn = &mut memory.worn[next as usize];
        // Most phrases may close with a trill.
        let wears = match next {
            Kind::Trill => taste.closed,
            _ => taste.wears,
        };
        let row = if self.last == Kind::None {
            0.0
        } else {
            taste.in_a_row
        };
        let cost = row + wears * *worn;
        *worn += 1.0;
        (cost, memory)
    }
}

/// The kinds that may go on a note, none among them, with what each costs
/// there and how it is played.
type Options = Vec<(Kind, f64, Option<Ornament>)>;

/// The melody and what is heard of its form.
struct Tune<'a, 'n> {
    track: &'a Track,
    harmony: &'a Harmony,
    /// Whether the chords are heard with it.
    chords: bool,
    notes: &'a [(usize, &'n TrackNote)],
    ends: Vec<f64>,
    again: Vec<Again>,
    places: Vec<Option<Place>>,
}

/// Ornaments for `melody` by `taste`, over a harmony whose chords are heard with it
/// or not.
pub(super) fn along<'a>(
    melody: &Line<'a>,
    track: &Track,
    bars: &Bars,
    amount: f64,
    (harmony, chords): (&Harmony, bool),
    taste: &Taste,
) -> Vec<(usize, Ornamented<'a>)> {
    let (places, weights) = places(melody, bars);
    let tune = Tune {
        track,
        harmony,
        chords,
        notes: melody,
        ends: endings(melody, &weights, harmony),
        again: repeats(melody),
        places,
    };
    let price = price(&taste.prices, amount);
    let options = |i| tune.options(i, price, taste);
    let options: Vec<Options> = (0..melody.len()).map(options).collect();
    let counts: Vec<usize> = options.iter().map(Vec::len).collect();
    let ways = cheapest(&counts, |i, choice, memory: &Memory, chosen| {
        let (kind, own, _) = options[i][choice];
        let last = tune.again[i].last;
        let before = last.and_then(|last| Some(options[last][chosen.at(last)?].0));
        let closing = matches!(kind, Kind::None | Kind::Trill);
        let as_before = !closing && before == Some(kind);
        let cost = own + if as_before { AS_BEFORE } else { 0.0 };
        let (more, memory) = memory.then(kind, melody[i].1.start, taste);
        (cost + more, memory)
    });
    let picked = ways.into_iter().zip(&options).zip(melody);
    let picked = picked.filter_map(|((choice, options), &(at, note))| {
        let ornament = options[choice].2?;
        Some((at, Ornamented { note, ornament }))
    });
    picked.collect()
}

/// How much the note `i` leads by step into one that sounds like the last of a phrase;
/// 0 where that is little.
pub(super) fn closes(notes: &[(usize, &TrackNote)], ends: &[f64], i: usize) -> f64 {
    // Closing into the note a step away.
    let closing = |i| closes_by_step(notes, ends, i);
    // Of two such notes the one nearer to the end.
    let closes = closing(i) * (1.0 - closing(i + 1));
    if closes >= ENDS { closes } else { 0.0 }
}

/// How much each note closes a phrase of `track`, a melody of notes one after another: what a
/// recipe tells closing notes by.
#[cfg(feature = "tuning")]
pub fn closing(track: &Track, bars: &Bars, harmony: &Harmony) -> Vec<f64> {
    let notes = track.events.iter().enumerate();
    let line: Line = notes
        .filter_map(|(at, event)| match event {
            crate::Event::Note(note) => Some((at, note)),
            _ => None,
        })
        .collect();
    let ends = endings(&line, &places(&line, bars).1, harmony);
    (0..line.len()).map(|i| closes(&line, &ends, i)).collect()
}

fn price(prices: &[(f64, f64); 5], amount: f64) -> f64 {
    let after = prices.partition_point(|&(at, _)| at <= amount);
    let [(from, low), (to, high)] = match after {
        0 => return prices[0].1,
        after if after == prices.len() => return prices[after - 1].1,
        after => [prices[after - 1], prices[after]],
    };
    low + (high - low) * (amount - from) / (to - from)
}

impl Tune<'_, '_> {
    /// Whether `note` is of the chord under it.
    fn is_consonant(&self, note: &TrackNote) -> bool {
        const EARLY: i64 = 1_000;
        let chords = self.harmony.chords.iter();
        let under = chords.filter(|(start, _)| start.0 <= note.start.0.saturating_add(EARLY));
        under
            .max_by_key(|(start, _)| *start)
            .is_some_and(|(_, chord)| {
                let above = (key_of(note.pitch) + 12 - chord.root % 12) % 12;
                chord
                    .kind
                    .quality()
                    .into_iter()
                    .any(|tone| tone % 12 == above)
            })
    }

    fn options(&self, i: usize, price: f64, taste: &Taste) -> Options {
        let (at, note) = self.notes[i];
        let Some(place) = &self.places[i] else {
            return vec![(Kind::None, 0.0, None)];
        };
        let key = key_of(note.pitch);
        let before = i.checked_sub(1).map(|i| self.notes[i].1);
        let from = before.map_or(0, |before| i16::from(key) - i16::from(key_of(before.pitch)));
        let closes = closes(self.notes, &self.ends, i);
        let fits = |ornament| fits_ornament(self.track, at, ornament);
        // Long enough for a whole trill, a note that closes wants one.
        let whole = fits(Ornament::ClosedTrill);
        let wants = if whole { closes } else { 0.0 };
        let next = self.notes.get(i + 1).map(|next| next.1);
        let home = self.ends[i] >= ENDS && key % 12 == self.harmony.key.tonic % 12;
        let heard = Heard {
            length: note.length,
            beats: note.length.0 as f64 / place.beat_lasts,
            on_beat: matches!(place.beat, BAR | BEAT),
            from,
            to: next.map(|next| i16::from(key_of(next.pitch)) - i16::from(key)),
            first: before.is_none(),
            last: next.is_none(),
            slow: place.beat_lasts >= PULSE,
            after_short: before.is_some_and(|before| 3 * before.length.0 <= 2 * note.length.0),
            of_chord: self.chords && self.is_consonant(note),
            home,
            closes,
            fits: &fits,
        };
        let again = self.again[i];
        let verse = match again.times {
            0 if again.later => FIRST,
            0 => 0.0,
            times => AGAIN[(times - 1) % AGAIN.len()],
        };
        // As if whole paths were drawn by how cheap they are, but nothing gets
        // a place that does not suit it by a rare draw alone.
        let mut random = Random::new(sound_seed(self.track.seed, note.start, &[note.pitch]) as i64);
        let missed = wants * taste.closing;
        let mut options = vec![(Kind::None, missed, None)];
        for kind in KINDS {
            let even = random.next_double() * 0.998 + 0.001;
            let chance = (CHANCE * (-even.ln()).ln()).max(-taste.luck);
            let Some((cost, ornament)) =
                (taste.found)(kind, &heard).filter(|&(_, ornament)| fits(ornament))
            else {
                continue;
            };
            let (missed, verse) = match kind {
                Kind::Trill => (0.0, 0.0),
                _ => (missed, verse),
            };
            let cost = 1.0 + price + verse + cost + missed + chance;
            options.push((kind, cost, Some(ornament)));
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::testing::{bars, in_key, melody, on};
    use crate::arrange::{Figure, Key, Mode, OrnamentStyle, left_hand, ornaments};
    use crate::{Flute, Instrument, Organ};

    fn flute(notes: &[(u8, i64)]) -> Track {
        on(Instrument::Flute(Flute::default()), melody(notes))
    }

    fn c_major(track: &Track, bars: &Bars) -> Harmony {
        in_key(track, bars, Key::new(0, Mode::Major))
    }

    /// The first half of Ode to Joy, in C.
    const ODE: [(u8, i64); 15] = [
        (64, 1),
        (64, 1),
        (65, 1),
        (67, 1),
        (67, 1),
        (65, 1),
        (64, 1),
        (62, 1),
        (60, 1),
        (60, 1),
        (62, 1),
        (64, 1),
        (62, 2),
        (60, 1),
        (60, 2),
    ];

    fn chosen(track: &Track, seed: u64, amount: f64) -> Vec<(usize, Ornament)> {
        let bars = bars(12, 4);
        let harmony = c_major(track, &bars);
        let track = track.clone().seed(seed);
        ornaments(&track, &bars, OrnamentStyle::Galant, amount, Some(&harmony))
    }

    /// A whole trill on the note before the last of a phrase and hardly anywhere
    /// else, and never two ornaments in a row.
    #[test]
    fn closes_a_phrase_with_a_trill() {
        let track = flute(&ODE);
        let (mut closed, mut others) = (0, 0);
        for seed in 0..100 {
            let signs = chosen(&track, seed, 0.5);
            for (at, _) in signs.iter().filter(|sign| sign.1 == Ornament::ClosedTrill) {
                *(if *at == 12 { &mut closed } else { &mut others }) += 1;
            }
            assert!(signs.windows(2).all(|pair| pair[0].0 + 1 < pair[1].0));
            assert!(signs.iter().all(|sign| sign.0 != 14), "{signs:?}");
        }
        assert!(closed > 90 && others < 5, "{closed} {others}");
    }

    /// More by amount, none at 0, the same for a seed; few at a half, as spice.
    #[test]
    fn adds_more_by_amount() {
        let track = flute(&ODE);
        let count = |amount| {
            let counts = (0..100).map(|seed| chosen(&track, seed, amount).len());
            counts.sum::<usize>() as f64 / 100.0
        };
        let counts = [0.0, 0.25, 0.5, 0.75, 1.0].map(count);
        assert_eq!(counts[0], 0.0);
        assert!(
            counts.windows(2).all(|pair| pair[0] < pair[1]),
            "{counts:?}"
        );
        assert!((1.0..3.0).contains(&counts[2]), "{counts:?}");
        assert!(counts[4] < 7.5, "{counts:?}");
        assert_eq!(chosen(&track, 3, 0.5), chosen(&track, 3, 0.5));
        for (at, cost) in QUANTZ.prices {
            assert_eq!(price(&QUANTZ.prices, at), cost);
        }
    }

    /// A long note after a short one is leaned on from the side the tune comes
    /// from, where it is of the chord and that is heard; not where it is home.
    #[test]
    fn leans_on_long_notes_of_the_chord() {
        let tune = [
            (64, 1),
            (65, 1),
            (67, 2),
            (69, 1),
            (68, 1),
            (67, 2),
            (65, 1),
            (62, 1),
            (60, 4),
            (62, 4),
            (60, 4),
        ];
        let track = flute(&tune);
        let bars = bars(6, 4);
        let harmony = c_major(&track, &bars);
        let leans =
            |track: &Track, harmony: Option<&Harmony>| {
                let mut leans = Vec::new();
                for seed in 0..100 {
                    let track = track.clone().seed(seed);
                    let signs = ornaments(&track, &bars, OrnamentStyle::Galant, 1.0, harmony);
                    leans.extend(signs.into_iter().filter(|(_, sign)| {
                        matches!(sign, Ornament::LeanAbove | Ornament::LeanBelow)
                    }));
                }
                leans
            };
        assert_eq!(leans(&track, None), []);
        let organ = on(Instrument::Organ(Organ::default()), melody(&tune));
        let both = left_hand(organ, &bars, Figure::Held, &harmony).unwrap();
        for leans in [leans(&track, Some(&harmony)), leans(&both, None)] {
            assert!(leans.contains(&(2, Ornament::LeanBelow)), "{leans:?}");
            assert!(leans.contains(&(5, Ornament::LeanAbove)), "{leans:?}");
            let known = [(2, Ornament::LeanBelow), (5, Ornament::LeanAbove)];
            assert!(leans.iter().all(|lean| known.contains(lean)), "{leans:?}");
        }
    }

    /// A tune that comes back is richer the first two times, and then again
    /// nearly as written.
    #[test]
    fn varies_a_tune_that_comes_back() {
        let line = [
            (64, 1),
            (65, 1),
            (67, 1),
            (69, 1),
            (67, 2),
            (65, 1),
            (64, 1),
            (62, 2),
            (64, 1),
            (62, 1),
            (60, 4),
        ];
        let track = flute(&line.repeat(4));
        let mut counts = [0; 4];
        for seed in 0..200 {
            for (at, _) in chosen(&track, seed, 0.6) {
                counts[at / line.len()] += 1;
            }
        }
        assert!(counts[0] < counts[1] && counts[1] < counts[2], "{counts:?}");
        assert!(counts[3] < counts[0], "{counts:?}");
    }
}
