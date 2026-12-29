//! The organ's stops, and those drawn together.

/// A stop: one rank of pipes, four for the mixture.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrganStop {
    Gedackt8,
    Principal8,
    Octave4,
    /// Never breaks back: an octave lower it would sound a fifth above
    /// the key, no partial of it.
    Quint2_2_3,
    /// An octave lower from C♯5 (MIDI 73) on, where it would sound above
    /// C7.
    Superoctave2,
    /// Four ranks (1⅓′, 1′, ⅔′, ½′), each an octave lower from a key of
    /// its own (C6, C5, G5, G4).
    MixtureIV,
    Trumpet8,
    Oboe8,
    /// Covered and deep, an octave below the key.
    Bourdon16,
    /// The Koppelflöte: round and bright, an octave above the key.
    Flute4,
    /// Thin and nasal, a reed for a melody of its own.
    Krummhorn8,
}

impl OrganStop {
    /// Every stop, in the order they are drawn (the order of the tone's
    /// ranks).
    pub const ALL: &[OrganStop] = &[
        OrganStop::Gedackt8,
        OrganStop::Principal8,
        OrganStop::Octave4,
        OrganStop::Quint2_2_3,
        OrganStop::Superoctave2,
        OrganStop::MixtureIV,
        OrganStop::Trumpet8,
        OrganStop::Oboe8,
        OrganStop::Bourdon16,
        OrganStop::Flute4,
        OrganStop::Krummhorn8,
    ];

    /// The footage on its knob, in feet: 16, 8, 4, 8/3, 2; the mixture's
    /// longest rank, 4/3.
    pub fn footage(self) -> f64 {
        self.ranks()[0].footage
    }

    /// The Trumpet, the Oboe and the Krummhorn; the others are flue stops.
    pub fn is_reed(self) -> bool {
        matches!(
            self,
            OrganStop::Trumpet8 | OrganStop::Oboe8 | OrganStop::Krummhorn8
        )
    }
}

/// The stops drawn together: a set, so equal whatever the order they were
/// drawn in. Any stops but none sound together (a 4′ alone sounds an
/// octave up); none is [`crate::Error::InvalidRegistration`]. Its
/// `Debug` lists the stops, as `Registration[Gedackt8, Octave4]`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Registration {
    stops: u16,
}

const fn of(stops: &[OrganStop]) -> Registration {
    let mut bits = 0;
    let mut i = 0;
    while i < stops.len() {
        bits |= 1 << stops[i] as u16;
        i += 1;
    }
    Registration { stops: bits }
}

impl Registration {
    /// The Gedackt alone: round, covered.
    pub const SOFT: Registration = of(&[OrganStop::Gedackt8]);
    /// The Principal 8′ with the Octave 4′. The default.
    pub const LIGHT: Registration = of(&[OrganStop::Principal8, OrganStop::Octave4]);
    /// `LIGHT` with the Quint 2⅔′ and the Superoctave 2′.
    pub const BRIGHT: Registration = of(&[
        OrganStop::Principal8,
        OrganStop::Octave4,
        OrganStop::Quint2_2_3,
        OrganStop::Superoctave2,
    ]);
    /// `BRIGHT` with the Mixture IV.
    pub const PLENUM: Registration = of(&[
        OrganStop::Principal8,
        OrganStop::Octave4,
        OrganStop::Quint2_2_3,
        OrganStop::Superoctave2,
        OrganStop::MixtureIV,
    ]);
    /// The Trumpet 8′ alone: bright, brassy.
    pub const TRUMPET: Registration = of(&[OrganStop::Trumpet8]);
    /// The Oboe 8′ alone: soft, nasal.
    pub const OBOE: Registration = of(&[OrganStop::Oboe8]);
    /// The Gedackt with the Flute 4′: light and clear, softer than `LIGHT`.
    pub const FLUTES: Registration = of(&[OrganStop::Gedackt8, OrganStop::Flute4]);
    /// `PLENUM` over the Bourdon 16′: the full organ, for the end of a hymn.
    pub const FULL: Registration = Registration::PLENUM.with(OrganStop::Bourdon16);
    /// The Krummhorn 8′ alone: thin, nasal.
    pub const KRUMMHORN: Registration = of(&[OrganStop::Krummhorn8]);
    /// The nine above, from `SOFT` to `KRUMMHORN`.
    pub const PRESETS: &[Registration] = &[
        Registration::SOFT,
        Registration::LIGHT,
        Registration::BRIGHT,
        Registration::PLENUM,
        Registration::TRUMPET,
        Registration::OBOE,
        Registration::FLUTES,
        Registration::FULL,
        Registration::KRUMMHORN,
    ];

    /// These stops; repeats count once.
    pub fn new(stops: &[OrganStop]) -> Registration {
        of(stops)
    }

    pub const fn with(self, stop: OrganStop) -> Registration {
        Registration {
            stops: self.stops | 1 << stop.index(),
        }
    }

    pub fn without(self, stop: OrganStop) -> Registration {
        Registration {
            stops: self.stops & !(1 << stop.index()),
        }
    }

    pub fn contains(self, stop: OrganStop) -> bool {
        self.stops & 1 << stop.index() != 0
    }

    /// The stops drawn, in [`OrganStop::ALL`]'s order.
    pub fn stops(self) -> impl Iterator<Item = OrganStop> {
        OrganStop::ALL
            .iter()
            .copied()
            .filter(move |&stop| self.contains(stop))
    }

    pub fn is_empty(self) -> bool {
        self.stops == 0
    }

    /// The stops as a bit set, bit `n` for the stop at `n` in
    /// [`OrganStop::ALL`].
    pub(crate) fn bits(self) -> u16 {
        self.stops
    }
}

impl core::fmt::Debug for Registration {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Registration")?;
        f.debug_list().entries(self.stops()).finish()
    }
}

impl Default for Registration {
    fn default() -> Registration {
        Registration::LIGHT
    }
}
