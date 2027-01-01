//! Which strokes each way of strumming has in a bar.

use crate::arrange::metre::Grid;
use crate::arrange::tune::Metre;

/// How a guitar strums, for [`Strumming::style`](crate::arrange::Strumming::style).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum StrumStyle {
    /// Down and up, open: goes with most songs.
    #[default]
    Folk,
    /// Down, up, down on every three eighths: jigs, slip jigs and other quick tunes in
    /// 6/8, 9/8 and 12/8. In other metres as [`StrumStyle::Folk`].
    Jig,
    /// One stroke down on each beat, left to ring: slow songs.
    Calm,
    /// The bass on the strong beats, the chord after it: country and dances.
    BassAndStrum,
    /// Strokes down on every eighth, muted by the palm but for the second and the
    /// fourth beat.
    Rock,
    /// Plucked by the fingers over a steady bass, much of it off the beat, in a pattern
    /// of two bars.
    BossaNova,
}

/// Which strings of a grip a stroke strikes, and how.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Strings {
    All,
    /// The four highest, for a weak stroke down.
    Upper,
    /// The three highest, for one up.
    Treble,
    /// The three lowest, under the palm.
    Muted,
    /// The lowest alone.
    Bass,
    /// The fifth of the bass alone; the bass where the chord is new.
    Fifth,
    /// The fifth below the bass alone; the bass where the grip leaves no string for it.
    FifthBelow,
    /// The three highest, plucked at once by the fingers.
    Plucked,
    /// The same with the bass, by the thumb.
    Pinched,
}

impl Strings {
    /// Whether it strikes the lowest string of a new chord.
    pub(super) fn has_bass(self) -> bool {
        matches!(
            self,
            Strings::All
                | Strings::Muted
                | Strings::Bass
                | Strings::Fifth
                | Strings::FifthBelow
                | Strings::Pinched
        )
    }
}

/// A stroke of a bar: the eighth it is on, and its level.
#[derive(Clone, Copy)]
pub(super) struct Stroke {
    pub(super) eighth: i64,
    pub(super) strings: Strings,
    pub(super) gain_db: f64,
}

const fn on(eighth: i64, strings: Strings, gain_db: f64) -> Stroke {
    Stroke {
        eighth,
        strings,
        gain_db,
    }
}

const fn all(eighth: i64, gain_db: f64) -> Stroke {
    on(eighth, Strings::All, gain_db)
}

const fn down(eighth: i64, gain_db: f64) -> Stroke {
    on(eighth, Strings::Upper, gain_db)
}

const fn up(eighth: i64, gain_db: f64) -> Stroke {
    on(eighth, Strings::Treble, gain_db)
}

const fn muted(eighth: i64) -> Stroke {
    on(eighth, Strings::Muted, MUTED)
}

const THREE_FOUR: &[Stroke] = &[all(0, 0.0), down(2, -2.6), down(4, -3.1), up(5, -4.7)];
const SIX_EIGHT: &[Stroke] = &[all(0, 0.0), up(2, -3.7), down(3, -1.3), up(5, -3.7)];
const JIG: &[Stroke] = &[
    all(0, 0.0),
    up(1, WITHIN_THREE),
    down(2, END_OF_THREE),
    down(3, -1.3),
    up(4, WITHIN_THREE),
    down(5, END_OF_THREE),
];
const FOUR_FOUR: &[Stroke] = &[
    all(0, 0.0),
    down(2, -2.9),
    up(3, -3.3),
    up(5, -3.7),
    down(6, -1.9),
    up(7, -3.3),
];
/// With a chord that changes in the middle.
const FOUR_FOUR_CHANGING: &[Stroke] = &[
    all(0, 0.0),
    down(2, -2.9),
    up(3, -3.7),
    all(4, -0.7),
    down(6, -2.5),
    up(7, -3.3),
];

const CALM_FOUR: &[Stroke] = &[all(0, 0.0), down(2, -2.9), all(4, -1.3), down(6, -2.9)];

const BASS_FOUR: &[Stroke] = &[
    on(0, Strings::Bass, 0.0),
    down(2, STRUM),
    on(4, Strings::Fifth, LATER_BASS),
    down(6, STRUM),
];
/// The bass alternates from bar to bar while the chord stays.
const BASS_THREE: [&[Stroke]; 2] = [
    &[
        on(0, Strings::Bass, 0.0),
        down(2, STRUM),
        down(4, STRUM - 0.5),
    ],
    &[
        on(0, Strings::Fifth, 0.0),
        down(2, STRUM),
        down(4, STRUM - 0.5),
    ],
];

const ROCK_FOUR: &[Stroke] = &[
    muted(0),
    muted(1),
    all(2, 0.0),
    muted(3),
    muted(4),
    muted(5),
    all(6, 0.0),
    muted(7),
];
const ROCK_THREE: &[Stroke] = &[
    muted(0),
    muted(1),
    all(2, 0.0),
    muted(3),
    all(4, -0.7),
    muted(5),
];

/// The fingers play the clave of the bossa nova, from its bar of three strokes on.
const BOSSA: [&[Stroke]; 2] = [
    &[
        on(0, Strings::Pinched, 0.0),
        on(3, Strings::Plucked, -1.0),
        on(4, Strings::FifthBelow, LATER_BASS),
        on(6, Strings::Plucked, -2.0),
    ],
    &[
        on(0, Strings::Bass, 0.0),
        on(2, Strings::Plucked, -2.0),
        on(4, Strings::FifthBelow, LATER_BASS),
        on(5, Strings::Plucked, -1.0),
    ],
];

/// On the beats and between them, in other metres.
const ON_BEAT: f64 = -2.2;
const OFF_BEAT: f64 = -3.9;

/// On the second and the third part of a beat in threes.
const WITHIN_THREE: f64 = -4.7;
const END_OF_THREE: f64 = -3.1;

/// A chord after its bass, and a bass on a later beat than the first.
const STRUM: f64 = -2.0;
const LATER_BASS: f64 = -1.0;

/// A stroke under the palm, which makes it softer still.
const MUTED: f64 = -1.0;

impl StrumStyle {
    /// The strokes of the bar at `start`, in order, and the ticks of what they count as
    /// an eighth; none where they follow the beats. `since`: the start of the chord at
    /// the bar line. `changes`: another follows in the middle.
    pub(super) fn bar(
        self,
        grid: &Grid,
        (start, downbeat, since): (i64, i64, i64),
        quarter: i64,
        changes: bool,
    ) -> Option<(&'static [Stroke], i64)> {
        let metre = grid.metre_at(start);
        let bar = grid.bar_at(start);
        // A waltz in 3/8 is that in 3/4 in sixteenths.
        let three = metre == Metre::new(3, 4) || metre == Metre::new(3, 8);
        let eighth = if three { bar / 6 } else { quarter / 2 };
        let four = bar == 4 * quarter;
        let strokes = match self {
            StrumStyle::Folk | StrumStyle::Jig if three => THREE_FOUR,
            StrumStyle::Folk if metre == Metre::new(6, 8) => SIX_EIGHT,
            StrumStyle::Jig if metre == Metre::new(6, 8) => JIG,
            StrumStyle::Folk | StrumStyle::Jig if four && changes => FOUR_FOUR_CHANGING,
            StrumStyle::Folk | StrumStyle::Jig if four => FOUR_FOUR,
            StrumStyle::Calm if four => CALM_FOUR,
            StrumStyle::BassAndStrum if three => {
                // The bar in which a chord starts late is not one of its own.
                let bars = (grid.between(since, start) + bar - 1).div_euclid(bar);
                BASS_THREE[bars.rem_euclid(2) as usize]
            }
            StrumStyle::BassAndStrum if four => BASS_FOUR,
            StrumStyle::Rock if three => ROCK_THREE,
            StrumStyle::Rock if four => ROCK_FOUR,
            // In 2/4 it is written in sixteenths.
            StrumStyle::BossaNova if four || metre == Metre::new(2, 4) => {
                let bars = grid.between(downbeat, start).div_euclid(bar);
                return Some((BOSSA[bars.rem_euclid(2) as usize], bar / 8));
            }
            _ => return None,
        };
        Some((strokes, eighth))
    }

    /// The stroke on a beat that is no bar line, the `beat`th from 0 on, or on one.
    pub(super) fn on_beat(self, beat: i64, bar_line: bool) -> (Strings, f64) {
        match self {
            StrumStyle::Folk | StrumStyle::Jig | StrumStyle::Calm if bar_line => {
                (Strings::All, 0.0)
            }
            StrumStyle::Folk | StrumStyle::Jig | StrumStyle::Calm => (Strings::Upper, ON_BEAT),
            StrumStyle::BassAndStrum | StrumStyle::BossaNova if bar_line => (Strings::Bass, 0.0),
            StrumStyle::BassAndStrum if beat % 2 == 1 => (Strings::Fifth, LATER_BASS),
            StrumStyle::BossaNova if beat % 2 == 1 => (Strings::FifthBelow, LATER_BASS),
            StrumStyle::BassAndStrum | StrumStyle::BossaNova => (Strings::Bass, LATER_BASS),
            StrumStyle::Rock if beat % 2 == 1 => (Strings::All, 0.0),
            StrumStyle::Rock => (Strings::Muted, MUTED),
        }
    }

    /// The strokes between a beat of `beat` ticks and the next, in order, each with the
    /// ticks since the beat. `compound`: the beat is in threes.
    pub(super) fn off_beat(
        self,
        beat: i64,
        compound: bool,
        eighth: i64,
    ) -> Vec<(i64, Strings, f64)> {
        // No shorter than a sixteenth.
        if beat % eighth != 0 {
            return Vec::new();
        }
        let third = beat / 3;
        let later = if compound { 2 * third } else { beat / 2 };
        match self {
            StrumStyle::Jig if compound => vec![
                (third, Strings::Treble, WITHIN_THREE),
                (2 * third, Strings::Upper, END_OF_THREE),
            ],
            StrumStyle::Folk | StrumStyle::Jig => vec![(later, Strings::Treble, OFF_BEAT)],
            StrumStyle::Calm => Vec::new(),
            StrumStyle::BassAndStrum => vec![(later, Strings::Upper, STRUM)],
            StrumStyle::Rock => {
                let eighths = 1..beat / eighth;
                eighths
                    .map(|i| (i * eighth, Strings::Muted, MUTED))
                    .collect()
            }
            StrumStyle::BossaNova => vec![(later, Strings::Plucked, STRUM)],
        }
    }

    /// What strikes a new chord where the bar has no stroke for it, and the last.
    pub(super) fn whole(self) -> Strings {
        match self {
            StrumStyle::BossaNova => Strings::Pinched,
            _ => Strings::All,
        }
    }
}
