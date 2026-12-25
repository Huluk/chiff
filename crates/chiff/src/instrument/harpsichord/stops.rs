//! The harpsichord's stops: which strings of a key the quills pluck.

use super::PluckedString;
use crate::synth::curve::Curve;

/// The harpsichord. A note is held for its length; then its jacks fall back
/// and damp the strings, gone within 400 ms, in the bass 812 ms. The seed varies the thud of key and jack; seed 0, the
/// default, thuds by the pitch alone.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Harpsichord {
    /// The stops drawn; by default [`HarpsichordRegistration::FULL`]. An
    /// empty registration is [`crate::Error::InvalidRegistration`].
    pub registration: HarpsichordRegistration,
}

impl Harpsichord {
    pub fn registration(self, registration: HarpsichordRegistration) -> Harpsichord {
        Harpsichord { registration }
    }
}

/// A stop: one string of every key, with the quills that pluck it.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HarpsichordStop {
    /// The 8′ choir plucked further from the end of the string: round.
    Back8,
    /// The 8′ choir plucked nearer the end of the string: more nasal.
    Front8,
    /// The strings an octave higher.
    Choir4,
    /// An 8′ choir muted by pads of leather or felt, the buff stop
    /// (German Lautenzug): dry, its overtones soon gone, like a lute. It
    /// has strings of its own here, so it sounds with any other stop.
    Lute8,
}

impl HarpsichordStop {
    pub const ALL: &[HarpsichordStop] = &[
        HarpsichordStop::Back8,
        HarpsichordStop::Front8,
        HarpsichordStop::Choir4,
        HarpsichordStop::Lute8,
    ];

    /// The footage on its knob, in feet: 8 or 4.
    pub fn footage(self) -> f64 {
        match self {
            HarpsichordStop::Choir4 => 4.0,
            _ => 8.0,
        }
    }

    /// The string it plucks.
    pub(super) const fn string(self) -> &'static PluckedString {
        match self {
            HarpsichordStop::Back8 => &BACK,
            HarpsichordStop::Front8 => &FRONT,
            HarpsichordStop::Choir4 => &FOUR,
            HarpsichordStop::Lute8 => &LUTE,
        }
    }
}

/// The stops drawn together: a set, so equal whatever the order they were
/// drawn in. Any stops but none sound together (the 4′ alone sounds an
/// octave up); none is [`crate::Error::InvalidRegistration`]. A note is as
/// loud whatever stops it sounds. Its `Debug` lists the stops, as
/// `HarpsichordRegistration[Back8, Choir4]`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct HarpsichordRegistration {
    stops: u8,
}

const fn of(stops: &[HarpsichordStop]) -> HarpsichordRegistration {
    let mut bits = 0;
    let mut i = 0;
    while i < stops.len() {
        bits |= 1 << stops[i] as u8;
        i += 1;
    }
    HarpsichordRegistration { stops: bits }
}

impl HarpsichordRegistration {
    /// One 8′ choir alone, the back one: clear and light.
    pub const SINGLE: HarpsichordRegistration = of(&[HarpsichordStop::Back8]);
    /// Both 8′ choirs.
    pub const DOUBLE: HarpsichordRegistration =
        of(&[HarpsichordStop::Back8, HarpsichordStop::Front8]);
    /// Both 8′ choirs and the 4′: brilliant. The default.
    pub const FULL: HarpsichordRegistration = of(&[
        HarpsichordStop::Back8,
        HarpsichordStop::Front8,
        HarpsichordStop::Choir4,
    ]);
    /// The lute stop alone.
    pub const LUTE: HarpsichordRegistration = of(&[HarpsichordStop::Lute8]);
    /// The four above, from `SINGLE` to `LUTE`.
    pub const PRESETS: &[HarpsichordRegistration] = &[
        HarpsichordRegistration::SINGLE,
        HarpsichordRegistration::DOUBLE,
        HarpsichordRegistration::FULL,
        HarpsichordRegistration::LUTE,
    ];

    /// These stops; repeats count once.
    pub fn new(stops: &[HarpsichordStop]) -> HarpsichordRegistration {
        of(stops)
    }

    pub fn with(self, stop: HarpsichordStop) -> HarpsichordRegistration {
        HarpsichordRegistration {
            stops: self.stops | 1 << stop as u8,
        }
    }

    pub fn without(self, stop: HarpsichordStop) -> HarpsichordRegistration {
        HarpsichordRegistration {
            stops: self.stops & !(1 << stop as u8),
        }
    }

    pub fn contains(self, stop: HarpsichordStop) -> bool {
        self.stops & 1 << stop as u8 != 0
    }

    /// The stops drawn, in [`HarpsichordStop::ALL`]'s order.
    pub fn stops(self) -> impl Iterator<Item = HarpsichordStop> {
        HarpsichordStop::ALL
            .iter()
            .copied()
            .filter(move |&stop| self.contains(stop))
    }

    pub fn is_empty(self) -> bool {
        self.stops == 0
    }

    /// The stops as a bit set, bit `n` for the stop at `n` in
    /// [`HarpsichordStop::ALL`].
    pub(crate) fn bits(self) -> u8 {
        self.stops
    }

    /// The strings of a key that sound.
    pub(super) fn strings(self) -> Vec<&'static PluckedString> {
        self.stops().map(HarpsichordStop::string).collect()
    }
}

impl core::fmt::Debug for HarpsichordRegistration {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("HarpsichordRegistration")?;
        f.debug_list().entries(self.stops()).finish()
    }
}

impl Default for HarpsichordRegistration {
    fn default() -> HarpsichordRegistration {
        HarpsichordRegistration::FULL
    }
}

/// Where the quills pluck the back 8′, as a share of the string: the
/// strings of the treble are short, but the jacks stand in one row.
const BACK_PLUCKED: &Curve = &[(36, 0.1), (48, 0.13), (60, 0.18), (72, 0.29), (84, 0.45)];

const BACK: PluckedString = PluckedString {
    cents: -0.3,
    pluck: BACK_PLUCKED,
    level: 1.0,
    muted: false,
};

const FRONT: PluckedString = PluckedString {
    cents: -0.3,
    pluck: &[(36, 0.08), (48, 0.105), (60, 0.165), (72, 0.25), (84, 0.4)],
    level: 0.8,
    muted: false,
};

const FOUR: PluckedString = PluckedString {
    cents: 1200.0,
    pluck: &[(48, 0.08), (60, 0.11), (72, 0.15), (84, 0.29)],
    level: 0.6,
    muted: false,
};

const LUTE: PluckedString = PluckedString {
    cents: 0.0,
    pluck: BACK_PLUCKED,
    level: 1.0,
    muted: true,
};
