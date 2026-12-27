//! Which ornaments a harpist adds, and where.
//!
//! Each ornament has a cost on each note, by its place in the tune, and one
//! after others; the cheapest way through the whole tune is played. What is
//! cheap where follows the advice of the harpist Andrew Lawrence-King on Irish
//! and 18th-century ornaments (`CREDITS.md`): shakes where a phrase closes, on
//! the note above its last or the one below, and longer ones on longer notes;
//! the last note struck up to where it is reached from below; leaning on a long
//! note after a short one; never two quick ornaments in a row. Where phrases
//! close is heard from the notes, more or less (`form.rs`). One just played
//! costs more, so that they vary, and a tune played again is ornamented more
//! than the first time and otherwise. The costs are set by ear and judgement.

use crate::arrange::bars::Bars;
use crate::arrange::form::{Again, endings, repeats};
use crate::arrange::hands::{Strike, strikes};
use crate::arrange::harmony::{Chord, Harmony};
use crate::arrange::ornaments::{BAR, Line, Ornamented, Place, place};
use crate::arrange::path::cheapest;
use crate::plan::ornaments::fits_ornament;
use crate::plan::rules::{key_of, sound_seed};
use crate::random::Random;
use crate::{Micros, Ornament, Track, TrackNote};

/// The beats from which a note is long.
const LONG: f64 = 1.4;

/// A beat this long is one of three, as in a slow 6/8 given by its beats.
const COMPOUND: Micros = Micros(1_000_000);

/// The shortest note with a quick ornament, and with a whole shake. From there
/// on a short one is less to the point.
const QUICK: Micros = Micros(300_000);
const SHAKEN: Micros = Micros(700_000);

/// How many semitones under the note a second voice is.
const SECOND: core::ops::RangeInclusive<u8> = 3..=9;

/// The lowest key of a chord made up.
const LOWEST: u8 = 40;

/// What an ornament costs at an amount: at 0 more than any place is worth.
const PRICES: [(f64, f64); 5] = [
    (0.0, 5.0),
    (0.25, 0.15),
    (0.5, -0.9),
    (0.75, -2.2),
    (1.0, -3.4),
];

/// What it costs to leave a closing note without a shake.
const CLOSING: f64 = 1.6;

/// How much a note must sound like an ending for one of its own ornaments.
const ENDS: f64 = 0.4;

/// What each ornament costs more where the tune is still to come again, where
/// it is played for the second time, and after that; and what it costs to play
/// the one of the time before.
const PLAIN_FIRST: f64 = 0.15;
const RICHER: [f64; 2] = [-0.35, -0.5];
const AS_BEFORE: f64 = 1.0;

/// How long an ornament is remembered, to 1/e, in µs: about a phrase.
const REMEMBERED: f64 = 8_000_000.0;

/// How far the seed moves a cost: this many times a draw from an extreme value
/// distribution, down by at most the second.
const CHANCE: (f64, f64) = (0.45, 1.1);

/// The metric weight from which a note is strong, and from which it is
/// stressed at all.
const STRONG: f64 = 1.0;
const STRESSED: f64 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    None,
    Shake,
    ShortShake,
    StrikeUp,
    Mordent,
    Lean,
    SecondVoice,
    RolledChord,
    FallingChord,
}

const KINDS: [Kind; 9] = [
    Kind::None,
    Kind::Shake,
    Kind::ShortShake,
    Kind::StrikeUp,
    Kind::Mordent,
    Kind::Lean,
    Kind::SecondVoice,
    Kind::RolledChord,
    Kind::FallingChord,
];

impl Kind {
    /// Whether it adds short notes to the melody.
    fn is_quick(self) -> bool {
        use Kind::{Lean, Mordent, ShortShake, StrikeUp};
        matches!(self, Kind::Shake | ShortShake | StrikeUp | Mordent | Lean)
    }

    /// What it costs more just after another of its kind. A tune may well close
    /// with shakes; chords at the same places soon sound the same.
    fn wears(self) -> f64 {
        match self {
            Kind::None => 0.0,
            Kind::Shake | Kind::ShortShake => 0.4,
            Kind::SecondVoice => 0.5,
            Kind::StrikeUp | Kind::Mordent | Kind::Lean => 0.9,
            Kind::RolledChord => 1.2,
            Kind::FallingChord => 1.5,
        }
    }
}

/// Ornaments for `melody` over the chords of `harmony`.
pub(super) fn along<'a>(
    melody: &Line<'a>,
    track: &Track,
    bars: &Bars,
    amount: f64,
    harmony: &Harmony,
) -> Vec<(usize, Ornamented<'a>)> {
    let Ok(sounding) = strikes(track) else {
        return Vec::new();
    };
    let places = melody.iter().enumerate().map(|(i, (_, note))| {
        let before = i.checked_sub(1).map(|i| melody[i].1);
        place(bars, before, note, melody.get(i + 1).map(|next| next.1))
    });
    let places: Vec<Option<Place>> = places.collect();
    let weights = melody.iter().zip(&places).map(|((_, note), place)| {
        let on_bar = place.as_ref().is_some_and(|place| place.beat == BAR);
        note.weight.unwrap_or(if on_bar { 1.0 } else { 0.3 })
    });
    let weights: Vec<f64> = weights.collect();
    let tune = Tune {
        track,
        bars,
        notes: melody,
        // A left hand or a fuller right one plays the chords.
        alone: track.events.len() == melody.len(),
        tonic: harmony.key.tonic,
        ends: endings(melody, &weights, harmony),
        again: repeats(melody),
        places,
        weights,
    };
    let tones = Tones::of(harmony, melody);
    let options = |i| tune.options(i, &tones, &sounding, price(amount));
    let options: Vec<Options> = (0..melody.len()).map(options).collect();
    let counts: Vec<usize> = options.iter().map(Vec::len).collect();
    let ways = cheapest(&counts, |i, choice, memory: &Memory, chosen| {
        let (kind, own, _) = options[i][choice];
        let last = tune.again[i].last;
        let before = last.and_then(|last| Some(options[last][chosen.at(last)?].0));
        let as_before = kind != Kind::None && before == Some(kind);
        let cost = own + if as_before { AS_BEFORE } else { 0.0 };
        let (more, memory) = memory.then(kind, melody[i].1.start);
        (cost + more, memory)
    });
    let picked = ways.into_iter().zip(&options).zip(melody);
    let picked = picked.filter_map(|((choice, options), &(at, note))| {
        let ornament = options[choice].2?;
        Some((at, Ornamented { note, ornament }))
    });
    picked.collect()
}

fn price(amount: f64) -> f64 {
    let after = PRICES.partition_point(|&(at, _)| at <= amount);
    let [(from, low), (to, high)] = match after {
        0 => return PRICES[0].1,
        after if after == PRICES.len() => return PRICES[after - 1].1,
        after => [PRICES[after - 1], PRICES[after]],
    };
    low + (high - low) * (amount - from) / (to - from)
}

/// What was played on the way to a note.
#[derive(Clone, Copy)]
struct Memory {
    last: Kind,
    /// How well each of [`KINDS`] is remembered, as of the time of the last
    /// ornament.
    worn: [f64; KINDS.len()],
    since: Micros,
}

impl Default for Memory {
    fn default() -> Memory {
        Memory {
            last: Kind::None,
            worn: [0.0; KINDS.len()],
            since: Micros(0),
        }
    }
}

impl Memory {
    /// What `next` costs at `start` after it, beside its own cost, and what is
    /// remembered then.
    fn then(&self, next: Kind, start: Micros) -> (f64, Memory) {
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
        let cost = after(self.last, next) + next.wears() * *worn;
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
    bars: &'a Bars,
    notes: &'a [(usize, &'n TrackNote)],
    alone: bool,
    tonic: u8,
    ends: Vec<f64>,
    again: Vec<Again>,
    places: Vec<Option<Place>>,
    weights: Vec<f64>,
}

impl Tune<'_, '_> {
    fn key(&self, i: usize) -> Option<u8> {
        self.notes.get(i).map(|(_, note)| key_of(note.pitch))
    }

    /// How much the note after `i`, or the same pitch played again after it,
    /// sounds like an ending; little where `i` does more, as that is the last
    /// note then and what follows a new start.
    fn closes(&self, i: usize) -> f64 {
        let next = self.ends.get(i + 1).copied().unwrap_or(0.0);
        let again = i + 2 < self.notes.len() && self.key(i + 1) == self.key(i + 2);
        let next = next.max(if again { self.ends[i + 2] } else { 0.0 });
        let own = self.ends[i];
        if own > next { next * (1.0 - own) } else { next }
    }

    fn options(&self, i: usize, tones: &Tones, sounding: &[Strike], price: f64) -> Options {
        let (at, note) = self.notes[i];
        let none = |cost| (Kind::None, cost, None);
        let before = i.checked_sub(1).map(|i| self.notes[i].1);
        let next = self.notes.get(i + 1).map(|next| next.1);
        let Some(place) = &self.places[i] else {
            return vec![none(0.0)];
        };
        let unit = if self.bars.division == 3 || place.beat_lasts >= COMPOUND.0 as f64 {
            place.beat_lasts / 3.0
        } else {
            place.beat_lasts
        };
        let long = note.length.0 as f64 >= LONG * unit;
        let weight = self.weights[i];
        let strong = weight >= STRONG;
        let key = key_of(note.pitch);
        let from = before.map(|note| i16::from(key) - i16::from(key_of(note.pitch)));
        let to = next.map(|note| i16::from(key_of(note.pitch)) - i16::from(key));
        // How much it is the last of a phrase, the first and the one before the
        // last.
        let ends = self.ends[i];
        let starts = i.checked_sub(1).map_or(1.0, |i| self.ends[i]);
        let closes = match to {
            Some(-2 | -1 | 1) => self.closes(i),
            _ => 0.0,
        };
        let wants = if long { closes } else { 0.0 };
        let last = next.is_none();
        let quick = note.length >= QUICK && (from != Some(0) || wants >= ENDS);
        let second = tones.second(note, self.notes.get(i + 1..).unwrap_or_default(), sounding);
        let chord = |count| tones.under(note, count);
        let when = |fits: bool, cost: f64, ornament| fits.then_some((cost, ornament));
        let by = |share: f64, from: f64, to: f64| from + share * (to - from);
        let found = |kind| match kind {
            Kind::None => None,
            Kind::Shake | Kind::ShortShake => {
                let worth = by(closes, 0.8, if long { -2.6 } else { -1.0 });
                let fits = quick && closes >= ENDS;
                let whole = note.length >= SHAKEN;
                if kind == Kind::Shake {
                    when(fits && whole, worth, Ornament::Shake)
                } else {
                    let short = if whole { 0.8 } else { 0.0 };
                    when(fits, worth + short, Ornament::ShortShake)
                }
            }
            Kind::StrikeUp => {
                let up = from.is_some_and(|from| from > 0);
                when(quick && up && long, by(ends, 0.6, -1.9), Ornament::StrikeUp)
            }
            Kind::Mordent => {
                let cost = if strong && long { 0.6 } else { 1.6 };
                when(quick && !last, cost, Ornament::Mordent)
            }
            Kind::Lean => {
                let after_short = before
                    .is_some_and(|before| before.length.0 as f64 <= 0.6 * note.length.0 as f64);
                let step = matches!(from, Some(-2..=-1 | 1..=2));
                let ornament = match from {
                    Some(..0) => Ornament::LeanAbove,
                    _ => Ornament::LeanBelow,
                };
                // Its tension is against a chord: bare, it is a wrong note.
                // Nor may it put off the tune's coming home.
                let home = ends >= ENDS && key % 12 == self.tonic % 12;
                let fits = !self.alone && !home && quick && long && step && after_short;
                when(fits, -0.6, ornament)
            }
            Kind::SecondVoice => {
                let (below, own) = second?;
                let cost = match weight {
                    STRONG.. => -1.0,
                    STRESSED.. => -0.6,
                    _ => 0.6,
                };
                when(!last, cost + own, Ornament::SecondVoice(below))
            }
            Kind::RolledChord => {
                let own: f64 = if strong && long { -0.7 } else { 1.0 };
                let first = match (before.is_none(), strong || long) {
                    (true, true) => -1.5,
                    (false, true) => -1.0,
                    (_, false) => -0.4,
                };
                let opens = starts >= ENDS;
                let count = if opens || long { 3 } else { 2 };
                let cost = own.min(by(starts, 1.0, first));
                when(self.alone, cost, Ornament::RolledChord(chord(count)))
            }
            Kind::FallingChord => {
                let fits = self.alone && long && ends >= ENDS;
                let cost = if last { -1.9 } else { by(ends, 1.0, -0.8) };
                when(fits, cost, Ornament::FallingChord(chord(3)))
            }
        };
        let again = self.again[i];
        let verse = match again.times {
            0 if again.later => PLAIN_FIRST,
            0 => 0.0,
            times => RICHER[times.min(RICHER.len()) - 1],
        };
        // As if whole paths were drawn by how cheap they are, but nothing gets
        // a place that does not suit it by a rare draw alone.
        let mut random = Random::new(sound_seed(self.track.seed, note.start, &[note.pitch]) as i64);
        let mut options = vec![none(wants * CLOSING)];
        for kind in KINDS {
            let even = random.next_double() * 0.998 + 0.001;
            let chance = (CHANCE.0 * (-even.ln()).ln()).max(-CHANCE.1);
            let Some((cost, ornament)) = found(kind) else {
                continue;
            };
            let shakes = matches!(kind, Kind::Shake | Kind::ShortShake);
            let missed = if shakes { 0.0 } else { wants * CLOSING };
            if fits_ornament(self.track, at, ornament) {
                let cost = 1.0 + price + verse + cost + missed + chance;
                options.push((kind, cost, Some(ornament)));
            }
        }
        options
    }
}

/// What `next` costs straight after `before`.
fn after(before: Kind, next: Kind) -> f64 {
    if before == Kind::None || next == Kind::None {
        return 0.0;
    }
    let more = if before.is_quick() && next.is_quick() {
        2.0
    } else if before == next || before != Kind::SecondVoice && next != Kind::SecondVoice {
        0.5
    } else {
        0.0
    };
    0.35 + more
}

/// The notes of the chords that go with the tune.
struct Tones {
    /// From when each chord has which pitch classes.
    chords: Vec<(Micros, [bool; 12])>,
}

impl Tones {
    /// A tone that the tune does not have is left out where it is not of the
    /// key, or next to a note of the tune that is not, as B♭ in a tune in D
    /// minor with a B: the chords found are often of a mode near its own.
    fn of(harmony: &Harmony, melody: &Line) -> Tones {
        let scale = harmony.key.scale();
        let mut sung = [false; 12];
        for (_, note) in melody {
            sung[usize::from(key_of(note.pitch) % 12)] = true;
        }
        let other = |class: usize| sung[class] && !scale[class];
        let goes = |class: usize| {
            sung[class] || scale[class] && !other((class + 1) % 12) && !other((class + 11) % 12)
        };
        let classes = |chord: &Chord| {
            let mut classes = [false; 12];
            for above in chord.kind.quality() {
                let class = usize::from((chord.root % 12 + above) % 12);
                classes[class] = goes(class);
            }
            classes
        };
        let mut chords = harmony.chords.clone();
        chords.sort_by_key(|chord| chord.0);
        let chords = chords.iter().map(|(start, chord)| (*start, classes(chord)));
        Tones {
            chords: chords.collect(),
        }
    }

    /// The pitch classes of the chord under `note`: none before the first.
    fn at(&self, note: &TrackNote) -> [bool; 12] {
        const EARLY: i64 = 1_000;
        let from = |chord: &(Micros, _)| chord.0.0 <= note.start.0.saturating_add(EARLY);
        let chord = self.chords.partition_point(from).checked_sub(1);
        chord.map_or([false; 12], |chord| self.chords[chord].1)
    }

    /// How far below `note` a second voice goes best, and what that costs: not
    /// low, where thirds are thick, nor on a string the melody or `sounding`
    /// needs.
    fn second(
        &self,
        note: &TrackNote,
        next: &[(usize, &TrackNote)],
        sounding: &[Strike],
    ) -> Option<(u8, f64)> {
        let key = key_of(note.pitch);
        let tones = self.at(note);
        let mut best: Option<(u8, f64)> = None;
        for below in SECOND {
            let Some(low) = key.checked_sub(below) else {
                break;
            };
            let taken = |other: &Strike| {
                other.key == low && other.start <= note.start && note.start < other.end
            };
            if !tones[usize::from(low % 12)] || sounding.iter().any(taken) {
                continue;
            }
            let soon = next.iter().take(2).any(|next| key_of(next.1.pitch) == low);
            let costs = [
                (low < 52 && below < 5, 0.6),
                (low < 48, 0.9),
                (soon, 0.5),
                (below > 4, 0.1),
            ];
            let cost = costs.iter().filter(|cost| cost.0).map(|cost| cost.1).sum();
            if best.is_none_or(|best| cost < best.1) {
                best = Some((below, cost));
            }
        }
        best
    }

    /// The next `count` tones under `note`, each at least a third below the one
    /// before, as [`Ornament::RolledChord`] has them.
    fn under(&self, note: &TrackNote, count: usize) -> [u8; 3] {
        let key = key_of(note.pitch);
        let tones = self.at(note);
        let mut chord = [0; 3];
        let mut below = 3;
        for tone in chord.iter_mut().take(count) {
            let lowest = key.saturating_sub(LOWEST);
            let next = (below..=lowest).find(|below| tones[usize::from((key - below) % 12)]);
            let Some(next) = next else {
                break;
            };
            *tone = next;
            below = next + 3;
        }
        chord
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::testing::{bars, melody, on, twinkle};
    use crate::arrange::{
        ChordKind, Figure, Key, Mode, OrnamentStyle, guess_key, harmonize, left_hand, ornaments,
        ornaments_over,
    };
    use crate::{Event, Harp, Instrument, Lead, Style, play_ornaments};

    fn harp(track: Track) -> Track {
        on(Instrument::Harp(Harp::default()), track)
    }

    /// The first half of Ode to Joy, in C.
    fn ode() -> Track {
        let mut track = melody(&[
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
        ]);
        track.instrument = Instrument::Harp(Harp::default());
        track
    }

    fn chosen(track: &Track, seed: u64, amount: f64) -> Vec<(usize, Ornament)> {
        let track = track.clone().seed(seed);
        ornaments(&track, &bars(5, 4), OrnamentStyle::Harp, amount)
    }

    fn is_quick(ornament: Ornament) -> bool {
        !matches!(
            ornament,
            Ornament::SecondVoice(_) | Ornament::RolledChord(_) | Ornament::FallingChord(_)
        )
    }

    /// A shake where the tune closes, on no other note, and no quick notes on
    /// one played again or two in a row.
    #[test]
    fn shakes_where_a_phrase_closes() {
        let mut shaken = 0;
        for seed in 0..100 {
            let ornaments = chosen(&ode(), seed, 0.33);
            let shakes = |o: &Ornament| matches!(o, Ornament::Shake | Ornament::ShortShake);
            let at: Vec<usize> = ornaments
                .iter()
                .filter_map(|(at, ornament)| shakes(ornament).then_some(*at))
                .collect();
            assert!(at.iter().all(|&at| at == 12), "{ornaments:?}");
            shaken += at.len();
            let quick: Vec<usize> = ornaments
                .iter()
                .filter_map(|&(at, ornament)| is_quick(ornament).then_some(at))
                .collect();
            assert!([1, 4, 9, 14].iter().all(|at| !quick.contains(at)));
            assert!(quick.windows(2).all(|pair| pair[0] + 1 < pair[1]));
        }
        assert!(shaken > 90, "{shaken}");
    }

    /// More by amount, none at 0, the same for a seed.
    #[test]
    fn adds_more_by_amount() {
        let count = |amount| {
            let counts = (0..50).map(|seed| chosen(&ode(), seed, amount).len());
            counts.sum::<usize>()
        };
        let counts = [0.0, 1e-6, 0.25, 0.33, 0.5, 0.75, 1.0].map(count);
        assert_eq!(counts[..2], [0, 0]);
        assert!(counts[1..].windows(2).all(|pair| pair[0] < pair[1]));
        assert!(counts[6] < 50 * 15);
        assert_eq!(chosen(&ode(), 3, 0.5), chosen(&ode(), 3, 0.5));
        assert!((1..9).any(|seed| chosen(&ode(), seed, 0.5) != chosen(&ode(), 0, 0.5)));
        for (at, cost) in PRICES {
            assert_eq!(price(at), cost);
        }
    }

    /// A tune played three times has more ornaments later than at first, and
    /// seldom the same on the same note.
    #[test]
    fn varies_a_tune_that_comes_again() {
        let mut keys: Vec<(u8, i64)> = Vec::new();
        for _ in 0..3 {
            let line = [64, 64, 65, 67, 67, 65, 64, 62, 60, 60, 62, 64];
            keys.extend(line.map(|key| (key, 1)));
            keys.extend([(62, 2), (60, 2)]);
        }
        let (track, notes) = (harp(melody(&keys)), keys.len() / 3);
        let (mut counts, mut same, mut both) = ([0; 3], 0, 0);
        for seed in 0..100 {
            let track = track.clone().seed(seed);
            let signs = ornaments(&track, &bars(12, 4), OrnamentStyle::Harp, 0.33);
            let on = |at: usize| signs.iter().find(|sign| sign.0 == at).map(|sign| sign.1);
            for i in 0..notes {
                let verses = [0, 1, 2].map(|verse| on(verse * notes + i));
                for (count, verse) in counts.iter_mut().zip(verses) {
                    *count += usize::from(verse.is_some());
                }
                if let [Some(first), Some(second), _] = verses {
                    both += 1;
                    let kind = core::mem::discriminant::<Ornament>;
                    same += usize::from(kind(&first) == kind(&second));
                }
            }
        }
        assert!(10 * counts[1] > 11 * counts[0], "{counts:?}");
        assert!(10 * counts[2] > 11 * counts[0], "{counts:?}");
        assert!(3 * same < both, "{same} of {both}");
    }

    /// The notes added are of the chords given, and every note written sounds
    /// on, in its own time but for a chord rolled just before it.
    #[test]
    fn plays_in_the_chords_and_the_time_of_the_notes() {
        let key = Key::new(0, Mode::Major);
        let given = Harmony::new(key, vec![(Micros(0), Chord::new(0, ChordKind::Major))]);
        for seed in 0..50 {
            let track = harp(twinkle()).seed(seed);
            let bars = bars(8, 4);
            let signs = ornaments_over(&track, &bars, OrnamentStyle::Harp, 1.0, &given);
            assert!(!signs.is_empty());
            for (at, sign) in signs {
                let Event::Note(written) = &track.events[at] else {
                    panic!()
                };
                let played = play_ornaments(track.clone(), &[(at, sign)], Some(key.scale()));
                let mut others = vec![&played.events[at]];
                others.extend(&played.events[track.events.len()..]);
                let end = |note: &TrackNote| note.start.0 + note.length.0;
                for event in others {
                    let Event::Note(note) = event else { panic!() };
                    let early = match sign {
                        Ornament::RolledChord(_) => 66_000,
                        _ => 0,
                    };
                    assert!(note.start.0 >= written.start.0 - early);
                    assert!(end(note) <= end(written));
                    if !is_quick(sign) && note.pitch != written.pitch {
                        assert!([0, 4, 7].contains(&(key_of(note.pitch) % 12)), "{sign:?}");
                    }
                }
                let Event::Note(held) = &played.events[at] else {
                    panic!()
                };
                assert_eq!((held.pitch, end(held)), (written.pitch, end(written)));
                assert!(3 * held.length.0 >= written.length.0, "{sign:?}");
            }
        }
    }

    /// Over a left hand it leaves the chords to that.
    #[test]
    fn leaves_the_chords_to_a_left_hand() {
        let bars = bars(5, 4);
        let key = guess_key(&ode(), &bars).unwrap();
        let harmony = harmonize(&ode(), &bars, key).unwrap();
        let both = left_hand(ode(), &bars, Figure::Broken, &harmony).unwrap();
        assert_eq!(both.style, Style::Harmony(Lead::Highest));
        for seed in 0..50 {
            let track = both.clone().seed(seed);
            let signs = ornaments_over(&track, &bars, OrnamentStyle::Harp, 1.0, &harmony);
            assert!(!signs.is_empty());
            for (at, sign) in signs {
                assert!(at < 15 && !matches!(sign, Ornament::RolledChord(_)));
                assert!(!matches!(sign, Ornament::FallingChord(_)));
            }
        }
    }

    /// It leans on a long note only over a left hand, and not where the tune comes
    /// home.
    #[test]
    fn leans_over_chords_but_not_home() {
        let tune = melody(&[
            (67, 1),
            (65, 1),
            (64, 1),
            (65, 1),
            (64, 4),
            (64, 2),
            (62, 2),
            (60, 4),
        ]);
        let (tune, bars) = (harp(tune), bars(4, 4));
        let harmony = harmonize(&tune, &bars, Key::new(0, Mode::Major)).unwrap();
        let both = left_hand(tune.clone(), &bars, Figure::Held, &harmony).unwrap();
        let leans = |track: &Track| {
            let signs = (0..100).flat_map(|seed| {
                let track = track.clone().seed(seed);
                ornaments_over(&track, &bars, OrnamentStyle::Harp, 1.0, &harmony)
            });
            let on =
                signs.filter(|(_, sign)| matches!(sign, Ornament::LeanAbove | Ornament::LeanBelow));
            on.map(|(at, _)| at).collect::<Vec<usize>>()
        };
        assert!(leans(&tune).is_empty());
        let over = leans(&both);
        assert!(
            !over.is_empty() && over.iter().all(|&at| at == 4),
            "{over:?}"
        );
    }

    /// Chords found in D minor for a tune with a B leave out the B♭.
    #[test]
    fn keeps_to_the_notes_of_the_tune() {
        let harmony = Harmony::new(
            Key::new(2, Mode::Minor),
            vec![
                (Micros(0), Chord::new(7, ChordKind::Minor)),
                (Micros(500_000), Chord::new(9, ChordKind::Major)),
            ],
        );
        let tones = |keys: [u8; 2]| {
            let track = melody(&keys.map(|key| (key, 1)));
            let notes = track.events.iter().enumerate();
            let line: Line = notes
                .filter_map(|(at, event)| match event {
                    Event::Note(note) => Some((at, note)),
                    _ => None,
                })
                .collect();
            let tones = Tones::of(&harmony, &line);
            [0, 1].map(|chord| {
                let classes = 0..12;
                let has = |&class: &usize| tones.chords[chord].1[class];
                classes.filter(has).collect::<Vec<usize>>()
            })
        };
        assert_eq!(tones([74, 77]), [vec![2, 7, 10], vec![4, 9]]);
        assert_eq!(tones([74, 71]), [vec![2, 7], vec![4, 9]]);
        assert_eq!(tones([74, 73]), [vec![2, 7, 10], vec![1, 4, 9]]);
    }
}
