//! Which ornaments a harpist adds, and where.
//!
//! Each ornament has a cost on each note, by its place in the phrase, and one
//! after another; the cheapest way through a phrase is played. What is cheap
//! where follows the advice of the harpist Andrew Lawrence-King on Irish and
//! 18th-century ornaments (`CREDITS.md`): shakes where a phrase closes, on the
//! note above its last or the one below, and longer ones on longer notes; the
//! last note struck up to where it is reached from below; leaning on a long
//! note after a short one; never two quick ornaments in a row. The costs are
//! set by ear and judgement.

use crate::arrange::bars::Bars;
use crate::arrange::hands::{Strike, strikes};
use crate::arrange::harmony::{Chord, Harmony};
use crate::arrange::ornaments::{BAR, Line, Ornamented, place};
use crate::improvise::expression::phrase_starts;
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
    (0.25, 0.66),
    (0.5, 0.0),
    (0.75, -1.2),
    (1.0, -2.4),
];

/// What it costs to leave a closing note without a shake.
const CLOSING: f64 = 1.6;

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
    let tones = Tones::of(harmony, melody);
    // A left hand or a fuller right one plays the chords.
    let alone = track.events.len() == melody.len();
    let phrases = phrase_starts(track).unwrap_or_default();
    let mut chosen = Vec::new();
    let mut from = 0;
    while from < melody.len() {
        let start = melody[from].1.start;
        let next = phrases.iter().find(|&&phrase| phrase > start);
        let to = next.map_or(melody.len(), |&next| {
            melody.partition_point(|(_, note)| note.start < next)
        });
        let phrase = Phrase {
            track,
            bars,
            notes: &melody[from..to],
            alone,
        };
        let options: Vec<Options> = (0..to - from)
            .map(|i| phrase.options(i, &tones, &sounding, price(amount)))
            .collect();
        let picked = cheapest(&options).into_iter().zip(phrase.notes);
        chosen.extend(picked.filter_map(|(ornament, &(at, note))| {
            let ornament = ornament?;
            Some((at, Ornamented { note, ornament }))
        }));
        from = to;
    }
    chosen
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

/// The kinds that may go on a note, none among them, with what each costs
/// there and how it is played.
type Options = Vec<(Kind, f64, Option<Ornament>)>;

/// One phrase of the melody.
struct Phrase<'a, 'n> {
    track: &'a Track,
    bars: &'a Bars,
    notes: &'a [(usize, &'n TrackNote)],
    alone: bool,
}

impl Phrase<'_, '_> {
    fn key(&self, i: usize) -> Option<u8> {
        self.notes.get(i).map(|(_, note)| key_of(note.pitch))
    }

    /// Whether the last pitch of the phrase is reached from note `i`, at most
    /// the third to last, and long at the end.
    fn closes(&self, i: usize, long: impl Fn(&TrackNote) -> bool) -> bool {
        let last = self.notes.len() - 1;
        let mut rest = i + 1..=last;
        i < last
            && i + 2 >= last
            && rest.all(|j| self.key(j) == self.key(last))
            && long(self.notes[last].1)
    }

    fn options(&self, i: usize, tones: &Tones, sounding: &[Strike], price: f64) -> Options {
        let (at, note) = self.notes[i];
        let none = |cost| (Kind::None, cost, None);
        let before = i.checked_sub(1).map(|i| self.notes[i].1);
        let next = self.notes.get(i + 1).map(|next| next.1);
        let Some(place) = place(self.bars, before, note, next) else {
            return vec![none(0.0)];
        };
        let unit = if self.bars.division == 3 || place.beat_lasts >= COMPOUND.0 as f64 {
            place.beat_lasts / 3.0
        } else {
            place.beat_lasts
        };
        let is_long = |note: &TrackNote| note.length.0 as f64 >= LONG * unit;
        let long = is_long(note);
        let weight = note
            .weight
            .unwrap_or(if place.beat == BAR { 1.0 } else { 0.3 });
        let strong = weight >= STRONG;
        let key = key_of(note.pitch);
        let from = before.map(|note| i16::from(key) - i16::from(key_of(note.pitch)));
        let to = next.map(|note| i16::from(key_of(note.pitch)) - i16::from(key));
        let closes = matches!(to, Some(-2 | -1 | 1)) && self.closes(i, is_long);
        let wants = closes && long;
        let last = next.is_none();
        let quick = note.length >= QUICK && (from != Some(0) || wants);
        let second = tones.second(note, self.notes.get(i + 1..).unwrap_or_default(), sounding);
        let chord = |count| tones.under(note, count);
        let when = |fits: bool, cost: f64, ornament| fits.then_some((cost, ornament));
        let found = |kind| match kind {
            Kind::None => None,
            Kind::Shake | Kind::ShortShake => {
                let worth = if long { -2.6 } else { -1.0 };
                let whole = note.length >= SHAKEN;
                if kind == Kind::Shake {
                    when(quick && closes && whole, worth, Ornament::Shake)
                } else {
                    let short = if whole { 0.8 } else { 0.0 };
                    when(quick && closes, worth + short, Ornament::ShortShake)
                }
            }
            Kind::StrikeUp => {
                let up = from.is_some_and(|from| from > 0);
                let cost = if last { -1.7 } else { 0.6 };
                when(quick && up && long, cost, Ornament::StrikeUp)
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
                when(quick && long && step && after_short, -0.6, ornament)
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
                let first = before.is_none();
                let cost = match (first, strong, long) {
                    (true, false, false) => -1.0,
                    (true, ..) => -1.8,
                    (false, true, true) => -0.7,
                    _ => 1.0,
                };
                let count = if first || long { 3 } else { 2 };
                when(self.alone, cost, Ornament::RolledChord(chord(count)))
            }
            Kind::FallingChord => {
                let fits = self.alone && last && long;
                when(fits, -2.0, Ornament::FallingChord(chord(3)))
            }
        };
        // As if whole paths were drawn by how cheap they are, but nothing gets
        // a place that does not suit it by a rare draw alone.
        let mut random = Random::new(sound_seed(self.track.seed, note.start, &[note.pitch]) as i64);
        let mut options = vec![none(if wants { CLOSING } else { 0.0 })];
        for kind in KINDS {
            let even = random.next_double() * 0.998 + 0.001;
            let chance = (0.3 * (-even.ln()).ln()).max(-0.8);
            let Some((cost, ornament)) = found(kind) else {
                continue;
            };
            let shakes = matches!(kind, Kind::Shake | Kind::ShortShake);
            let missed = if wants && !shakes { CLOSING } else { 0.0 };
            if fits_ornament(self.track, at, ornament) {
                let cost = 1.0 + price + cost + missed + chance;
                options.push((kind, cost, Some(ornament)));
            }
        }
        options
    }
}

/// What `next` costs after `before`.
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

/// The cheapest way through the `options` of each note, the first of equals.
fn cheapest(options: &[Options]) -> Vec<Option<Ornament>> {
    // For each note and each of its options, the cost up to there and the
    // option before.
    let mut paths: Vec<Vec<(f64, usize)>> = Vec::new();
    for (i, here) in options.iter().enumerate() {
        let reached = here.iter().map(|&(kind, own, _)| {
            let Some(before) = i.checked_sub(1) else {
                return (own, 0);
            };
            let ways = options[before].iter().zip(&paths[before]);
            let ways = ways.map(|(&(from, ..), &(cost, _))| cost + after(from, kind));
            let (cost, from) = least(ways);
            (cost + own, from)
        });
        paths.push(reached.collect());
    }
    let mut chosen = Vec::new();
    let last = paths.last().into_iter().flatten().map(|path| path.0);
    let mut at = least(last).1;
    for (path, here) in paths.iter().zip(options).rev() {
        chosen.push(here[at].2);
        at = path[at].1;
    }
    chosen.reverse();
    chosen
}

/// The least of `costs` and its index.
fn least(costs: impl Iterator<Item = f64>) -> (f64, usize) {
    let start = (f64::INFINITY, 0);
    costs.zip(0..).fold(
        start,
        |least, cost| {
            if cost.0 < least.0 { cost } else { least }
        },
    )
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
