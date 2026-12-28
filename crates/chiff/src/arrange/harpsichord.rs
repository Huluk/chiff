//! Which ornaments a harpsichordist adds, and where.
//!
//! After C. P. E. Bach, *Versuch über die wahre Art das Clavier zu spielen* I (1753),
//! chapter II, and F. Couperin, *L'art de toucher le clavecin* (1717)
//! (`doc/dev/arranging.md`): a trill closes a phrase; a half trill goes on a step down, a
//! mordent on steps and leaps up, never the other way round; a turn on a note of
//! moderate length; a long note is leaned on, from below with a mordent after it. The way
//! through the tune is found as for Quantz (`galant.rs`). The costs are by judgement.

use crate::arrange::galant::{ENDS, Heard, Kind, QUICK, Taste, closing_trill};
use crate::arrange::ornaments::{BAR, BEAT, LEAP_DOWN, LEAP_UP, Place, STEP_UP};
use crate::{Micros, Ornament};

/// The shortest note with a half trill, which may be on quick ones.
const HALF: Micros = Micros(240_000);

/// How many beats a note is held at least for a trill within a phrase.
const HELD: f64 = 1.9;

/// The most beats of a note with a turn: a longer one is left empty by it.
const TURNED: f64 = 1.6;

/// What each costs more in a quick piece: ornaments are for slow and moderate ones.
const HURRIED: f64 = 0.2;

/// How much more a slow piece takes to leaning, and how much less a quick one.
const TENDER: f64 = 0.3;

pub(super) const TASTE: Taste = Taste {
    prices: [
        (0.0, 6.0),
        (0.25, 0.7),
        (0.5, -0.5),
        (0.75, -1.0),
        (1.0, -1.7),
    ],
    found,
};

fn found(kind: Kind, note: &Heard) -> Option<(f64, Ornament)> {
    let hurried = if note.slow { 0.0 } else { HURRIED };
    let stands_out = note.length >= QUICK && note.on_beat;
    match kind {
        Kind::None => None,
        Kind::Trill if note.closes > 0.0 => closing_trill(note),
        Kind::Trill => {
            // The strings die away under a note held within a phrase.
            let held = stands_out && note.beats >= HELD && note.ends < ENDS && !note.last;
            // Its last two notes lead up, not down.
            let ornament = match note.to {
                Some(1..=2) => Ornament::ClosedTrill,
                _ => Ornament::Trill,
            };
            (held && note.from <= 0).then_some((0.4 + hurried, ornament))
        }
        Kind::Lean => {
            let ornament = match note.from {
                -4..=-1 => Ornament::LeanAbove,
                // From below it is the note before again.
                1..=2 if (note.fits)(Ornament::PortDeVoix) => Ornament::PortDeVoix,
                1..=2 => Ornament::LeanBelow,
                _ => return None,
            };
            let tender = if note.slow { -TENDER } else { TENDER };
            let fits = stands_out && note.may_wait && note.after_short;
            fits.then_some((-0.5 + tender, ornament))
        }
        Kind::HalfTrill => {
            let down = (-2..=-1).contains(&note.from) && !note.last;
            let long = note.length >= HALF && note.on_beat;
            (down && long).then_some((hurried, Ornament::ShortShake))
        }
        Kind::Mordent => {
            let own = match note.from {
                1..=2 => 0.2,
                3.. => 0.3,
                ..=-3 => 0.9,
                0 if note.first => 0.6,
                _ => return None,
            };
            let after_short = if note.after_short { 0.3 } else { 0.0 };
            stands_out.then_some((own - after_short + hurried, Ornament::Mordent))
        }
        Kind::Turn => {
            let up = match note.from {
                // On a note played again, where the tune goes on upwards.
                0 => !note.first && note.to.is_some_and(|to| to > 0),
                from => (1..=2).contains(&from),
            };
            let fits = stands_out && !note.last && up && note.beats <= TURNED;
            fits.then_some((0.5 + hurried, Ornament::Turn))
        }
    }
}

/// How often a note of a bass that rises to it has a mordent at an amount of 1, and
/// how much oftener where it leaps down after, as before a close.
const BASS: f64 = 0.3;
const BEFORE_A_LEAP: f64 = 2.0;

/// The ornaments that may go on a note of a left hand's line, and how likely each is:
/// mordents, which Bach says are played there most, though not written.
pub(super) fn bass(place: &Place, length: Micros, amount: f64) -> [(Ornament, f64); 3] {
    let rises = matches!(place.from, STEP_UP | LEAP_UP);
    let on_beat = matches!(place.beat, BAR | BEAT);
    let leaps = if place.to == LEAP_DOWN {
        BEFORE_A_LEAP
    } else {
        1.0
    };
    let share = if rises && on_beat && length >= QUICK {
        BASS * leaps * amount
    } else {
        0.0
    };
    [
        (Ornament::Mordent, share),
        (Ornament::Trill, 0.0),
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

    /// Half trills on steps down, mordents and turns never there, and one leans from
    /// below with a mordent; the tune closes with a whole trill.
    #[test]
    fn puts_each_where_bach_does() {
        let (track, all) = chosen(true, 1.0);
        let mut found = std::collections::BTreeMap::new();
        for (at, sign) in all.iter().flatten().filter(|sign| sign.0 < TUNE.len()) {
            let from = at.checked_sub(1).map(|i| key(&track, *at) - key(&track, i));
            match sign {
                Ornament::ShortShake => assert!(matches!(from, Some(-2..=-1)), "{at}"),
                Ornament::Mordent => assert!(!matches!(from, Some(-2..=-1)), "{at}"),
                Ornament::Turn => assert!(matches!(from, Some(0..=2)), "{at}"),
                Ornament::PortDeVoix => assert!(matches!(from, Some(1..=2)), "{at}"),
                Ornament::LeanAbove => assert!(matches!(from, Some(-4..=-1)), "{at}"),
                Ornament::ClosedTrill | Ornament::Trill => {}
                _ => panic!("{sign:?}"),
            }
            *found.entry(format!("{sign:?}")).or_insert(0) += 1;
        }
        assert!(found.len() >= 6, "{found:?}");
        let closed = all.iter().filter(|signs| {
            let last = TUNE.len() - 2;
            signs.contains(&(last, Ornament::ClosedTrill))
        });
        assert!(closed.count() > 180);
    }

    /// The bass gets mordents alone, on notes it rises to.
    #[test]
    fn has_mordents_in_the_bass() {
        let (track, all) = chosen(true, 1.0);
        let mut lower: Vec<_> = track.events.iter().enumerate().collect();
        lower.retain(|(_, event)| matches!(event, Event::Note(note) if note.hand == Hand::Lower));
        lower.sort_by_key(|(_, event)| match event {
            Event::Note(note) => note.start,
            _ => panic!("not a note"),
        });
        let mut count = 0;
        for (at, sign) in all.iter().flatten().filter(|sign| sign.0 >= TUNE.len()) {
            assert_eq!(*sign, Ornament::Mordent);
            let i = lower.iter().position(|(place, _)| place == at).unwrap();
            assert!(key(&track, *at) > key(&track, lower[i - 1].0));
            count += 1;
        }
        assert!(count > 100, "{count}");
    }

    /// More by amount, none at 0; no note is leaned on without its chord.
    #[test]
    fn adds_more_by_amount() {
        let count = |amount| {
            let (_, all) = chosen(false, amount);
            let leaned = [Ornament::LeanAbove, Ornament::PortDeVoix];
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
        assert!((0.12..0.25).contains(&counts[2]), "{counts:?}");
    }
}
