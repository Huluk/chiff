//! Which strokes each way of strumming has in a bar.
//!
//! A style is a [`Pattern`], a table without code of its own. For a new one write that and
//! name it in [`StrumStyle::pattern`]; `doc/dev/arranging.md` lists what else knows the
//! styles by name.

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
    /// Bars down on every eighth, muted by the palm but for the second and the
    /// fourth beat.
    Rock,
    /// Plucked by the fingers over a steady bass, much of it off the beat, in a pattern
    /// of two bars.
    BossaNova,
    /// The thumb plays the bass of a habanera, long, short and two even notes, and the
    /// fingers pluck the chord on the second beat: habaneras as La Paloma, in 2/4 or 4/4.
    Habanera,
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
    /// Whether it is one string, struck by the thumb.
    pub(super) fn is_alone(self) -> bool {
        matches!(self, Strings::Bass | Strings::Fifth | Strings::FifthBelow)
    }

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

/// A stroke of a bar: which of the bar's [parts](Bar::parts) it is on, and its level: that
/// of a chord, or for a string alone over what `alone` in `strums.rs` makes of it.
#[derive(Clone, Copy)]
pub(super) struct Stroke {
    pub(super) part: i64,
    pub(super) strings: Strings,
    pub(super) gain_db: f64,
}

const fn on(part: i64, strings: Strings, gain_db: f64) -> Stroke {
    Stroke {
        part,
        strings,
        gain_db,
    }
}

const fn all(part: i64, gain_db: f64) -> Stroke {
    on(part, Strings::All, gain_db)
}

const fn down(part: i64, gain_db: f64) -> Stroke {
    on(part, Strings::Upper, gain_db)
}

const fn up(part: i64, gain_db: f64) -> Stroke {
    on(part, Strings::Treble, gain_db)
}

const fn muted(part: i64) -> Stroke {
    on(part, Strings::Muted, MUTED)
}

/// The bars a style can have strokes of its own for.
#[derive(Clone, Copy, PartialEq)]
enum Bar {
    /// 4/4, 2/2 and others as long, in eighths.
    Four,
    /// 2/4, in sixteenths: as [`Bar::Four`] in notes half as long.
    Two,
    /// 3/4 in eighths and 3/8 in sixteenths.
    Three,
    /// 6/8, in eighths.
    Six,
}

impl Bar {
    /// That of `metre`, whose bars have `bar` ticks.
    fn of(metre: Metre, bar: i64, quarter: i64) -> Option<Bar> {
        match (metre.beats, metre.unit) {
            (3, 4 | 8) => Some(Bar::Three),
            (6, 8) => Some(Bar::Six),
            (2, 4) => Some(Bar::Two),
            _ => (bar == 4 * quarter).then_some(Bar::Four),
        }
    }

    /// How many equal parts its strokes are counted in, from 0 on.
    fn parts(self) -> i64 {
        match self {
            Bar::Four | Bar::Two => 8,
            Bar::Three | Bar::Six => 6,
        }
    }
}

/// The strokes of a bar, in order.
enum Bars {
    Every(&'static [Stroke]),
    /// The second where the chord changes in the middle of the bar.
    Changing(&'static [Stroke], &'static [Stroke]),
    /// In turn from bar to bar, from the first bar line of the tune on.
    InTurn([&'static [Stroke]; 2]),
    /// In turn from bar to bar, anew with each chord.
    InTurnByChord([&'static [Stroke]; 2]),
}

/// What a stroke strikes, and its level.
type Touch = (Strings, f64);

/// The strokes between two beats.
enum Between {
    Nothing,
    /// One half a beat later, or on the last third of a beat in threes.
    One(Touch),
    /// The same, but both of the later thirds of a beat in threes.
    Thirds {
        half: Touch,
        thirds: [Touch; 2],
    },
    /// On every eighth.
    Eighths(Touch),
}

/// A way of strumming.
pub(super) struct Pattern {
    /// The strokes of the bars that have their own.
    bars: &'static [(Bar, Bars)],
    /// In all others the strokes follow the beats: that on a bar line, those on the later
    /// beats in turn, from the second on, and those between.
    bar_line: Touch,
    beats: [Touch; 2],
    between: Between,
    /// What strikes a new chord where the bar has no stroke for it, and the last of all.
    pub(super) whole: Strings,
    /// Whether it ends as its strokes do, not on the whole chord, and strikes each new
    /// chord at the level of its place in the bar, not at that of the bar's stroke.
    pub(super) plain: bool,
}

const FOLK: Pattern = Pattern {
    bars: &[
        (Bar::Three, Bars::Every(THREE_FOUR)),
        (
            Bar::Six,
            Bars::Every(&[all(0, 0.0), up(2, -3.7), down(3, -1.3), up(5, -3.7)]),
        ),
        (Bar::Four, FOUR_FOUR),
    ],
    bar_line: (Strings::All, 0.0),
    beats: [(Strings::Upper, ON_BEAT); 2],
    between: Between::One((Strings::Treble, OFF_BEAT)),
    whole: Strings::All,
    plain: true,
};
const THREE_FOUR: &[Stroke] = &[all(0, 0.0), down(2, -2.6), down(4, -3.1), up(5, -4.7)];
const FOUR_FOUR: Bars = Bars::Changing(
    &[
        all(0, 0.0),
        down(2, -2.9),
        up(3, -3.3),
        up(5, -3.7),
        down(6, -1.9),
        up(7, -3.3),
    ],
    &[
        all(0, 0.0),
        down(2, -2.9),
        up(3, -3.7),
        all(4, -0.7),
        down(6, -2.5),
        up(7, -3.3),
    ],
);

const JIG: Pattern = Pattern {
    bars: &[
        (Bar::Three, Bars::Every(THREE_FOUR)),
        (
            Bar::Six,
            Bars::Every(&[
                all(0, 0.0),
                up(1, WITHIN_THREE),
                down(2, END_OF_THREE),
                down(3, -1.3),
                up(4, WITHIN_THREE),
                down(5, END_OF_THREE),
            ]),
        ),
        (Bar::Four, FOUR_FOUR),
    ],
    between: Between::Thirds {
        half: (Strings::Treble, OFF_BEAT),
        thirds: [
            (Strings::Treble, WITHIN_THREE),
            (Strings::Upper, END_OF_THREE),
        ],
    },
    plain: false,
    ..FOLK
};

const CALM: Pattern = Pattern {
    bars: &[(
        Bar::Four,
        Bars::Every(&[all(0, 0.0), down(2, -2.9), all(4, -1.3), down(6, -2.9)]),
    )],
    between: Between::Nothing,
    plain: false,
    ..FOLK
};

const BASS_AND_STRUM: Pattern = Pattern {
    bars: &[
        (
            Bar::Three,
            Bars::InTurnByChord([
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
            ]),
        ),
        (
            Bar::Four,
            Bars::Every(&[
                on(0, Strings::Bass, 0.0),
                down(2, STRUM),
                on(4, Strings::Fifth, LATER_BASS),
                down(6, STRUM),
            ]),
        ),
    ],
    bar_line: (Strings::Bass, 0.0),
    beats: [(Strings::Fifth, LATER_BASS), (Strings::Bass, LATER_BASS)],
    between: Between::One((Strings::Upper, STRUM)),
    whole: Strings::All,
    plain: false,
};

const ROCK: Pattern = Pattern {
    bars: &[
        (
            Bar::Three,
            Bars::Every(&[
                muted(0),
                muted(1),
                all(2, 0.0),
                muted(3),
                all(4, -0.7),
                muted(5),
            ]),
        ),
        (
            Bar::Four,
            Bars::Every(&[
                muted(0),
                muted(1),
                all(2, 0.0),
                muted(3),
                muted(4),
                muted(5),
                all(6, 0.0),
                muted(7),
            ]),
        ),
    ],
    bar_line: (Strings::Muted, MUTED),
    beats: [(Strings::All, 0.0), (Strings::Muted, MUTED)],
    between: Between::Eighths((Strings::Muted, MUTED)),
    whole: Strings::All,
    plain: false,
};

const BOSSA_NOVA: Pattern = Pattern {
    bars: &[(Bar::Four, BOSSA), (Bar::Two, BOSSA)],
    bar_line: (Strings::Bass, 0.0),
    beats: [
        (Strings::FifthBelow, LATER_BASS),
        (Strings::Bass, LATER_BASS),
    ],
    between: Between::One((Strings::Plucked, STRUM)),
    whole: Strings::Pinched,
    plain: false,
};
/// The fingers play the clave of the bossa nova, from its bar of three strokes on.
const BOSSA: Bars = Bars::InTurn([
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
]);

const HABANERA: Pattern = Pattern {
    bars: &[(Bar::Two, HABANERA_BASS), (Bar::Four, HABANERA_BASS)],
    beats: [(Strings::Fifth, LATER_BASS), (Strings::Bass, LATER_BASS)],
    ..BOSSA_NOVA
};
const HABANERA_BASS: Bars = Bars::Every(&[
    on(0, Strings::Bass, 0.0),
    on(3, Strings::Fifth, -2.5),
    on(4, Strings::Pinched, STRUM),
    on(6, Strings::Fifth, LATER_BASS),
]);

/// On the beats and between them, in bars without strokes of their own.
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
    pub(super) fn pattern(self) -> &'static Pattern {
        match self {
            StrumStyle::Folk => &FOLK,
            StrumStyle::Jig => &JIG,
            StrumStyle::Calm => &CALM,
            StrumStyle::BassAndStrum => &BASS_AND_STRUM,
            StrumStyle::Rock => &ROCK,
            StrumStyle::BossaNova => &BOSSA_NOVA,
            StrumStyle::Habanera => &HABANERA,
        }
    }
}

impl Pattern {
    /// The strokes of the bar at `start`, in order, and the ticks of one of its parts;
    /// none where they follow the beats. `since`: the start of the chord at the bar line.
    /// `changes`: another follows in the middle.
    pub(super) fn bar(
        &self,
        grid: &Grid,
        (start, downbeat, since): (i64, i64, i64),
        quarter: i64,
        changes: bool,
    ) -> Option<(&'static [Stroke], i64)> {
        let lasts = grid.bar_at(start);
        let bar = Bar::of(grid.metre_at(start), lasts, quarter)?;
        let (_, strokes) = self.bars.iter().find(|own| own.0 == bar)?;
        let turn = |bars: i64| bars.rem_euclid(2) as usize;
        let strokes = match strokes {
            Bars::Changing(_, strokes) if changes => strokes,
            Bars::Every(strokes) | Bars::Changing(strokes, _) => strokes,
            Bars::InTurn(two) => two[turn(grid.between(downbeat, start).div_euclid(lasts))],
            // The bar in which a chord starts late is not one of its own.
            Bars::InTurnByChord(two) => {
                two[turn((grid.between(since, start) + lasts - 1).div_euclid(lasts))]
            }
        };
        Some((strokes, lasts / bar.parts()))
    }

    /// The stroke on a beat that is no bar line, the `beat`th from 0 on, or on one.
    pub(super) fn on_beat(&self, beat: i64, bar_line: bool) -> Touch {
        match beat % 2 {
            _ if bar_line => self.bar_line,
            1 => self.beats[0],
            _ => self.beats[1],
        }
    }

    /// The strokes between a beat of `beat` ticks and the next, in order, each with the
    /// ticks since the beat. `compound`: the beat is in threes.
    pub(super) fn off_beat(&self, beat: i64, compound: bool, eighth: i64) -> Vec<(i64, Touch)> {
        // No shorter than a sixteenth.
        if beat % eighth != 0 {
            return Vec::new();
        }
        let third = beat / 3;
        match self.between {
            Between::Nothing => Vec::new(),
            Between::Thirds { thirds, .. } if compound => {
                vec![(third, thirds[0]), (2 * third, thirds[1])]
            }
            Between::One(struck) if compound => vec![(2 * third, struck)],
            Between::One(struck) | Between::Thirds { half: struck, .. } => vec![(beat / 2, struck)],
            Between::Eighths(struck) => (1..beat / eighth).map(|i| (i * eighth, struck)).collect(),
        }
    }
}
