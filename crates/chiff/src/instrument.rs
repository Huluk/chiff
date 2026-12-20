/// What plays a sound, with its options.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Instrument {
    /// A plain tone: six harmonics falling as 1/n.
    PlainTone(PlainTone),
    Piano(Piano),
    Harp(Harp),
    Harpsichord(Harpsichord),
    Guitar(Guitar),
    Flute(Flute),
    Clarinet(Clarinet),
}

/// An [`Instrument`] without its options.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstrumentKind {
    PlainTone,
    Piano,
    Harp,
    Harpsichord,
    Guitar,
    Flute,
    Clarinet,
}

/// What a sound may ask of an instrument: a note, or a way of playing
/// notes.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    /// A single note, [`crate::Sound::Note`]. Only during the port, while
    /// some instruments render nothing; removed before the first release.
    Note,
    /// Notes one after another, [`crate::Sound::Run`].
    Run,
    /// Notes at once as one gesture, [`crate::Sound::Chord`].
    Chord,
    /// A tongued onset, [`crate::Onset::Tongued`].
    Tongued,
    /// A step joined to the one before without an attack,
    /// [`crate::Join::Slur`].
    Slur,
}

/// The plain tone. No options yet.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlainTone {}

/// The piano. No options yet.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Piano {}

/// The harp. No options yet.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Harp {}

/// The harpsichord. No options yet.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Harpsichord {}

/// The clarinet. No options yet.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clarinet {}

/// The flute.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Flute {
    /// The kind that plays every note; by default none, the kinds blended
    /// by pitch.
    pub kind: Option<FluteKind>,
}

impl Flute {
    /// Every note played by `kind`.
    pub fn kind(self, kind: FluteKind) -> Flute {
        Flute { kind: Some(kind) }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FluteKind {
    Bass,
    Alto,
    Concert,
    Piccolo,
}

/// The guitar.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Guitar {
    pub strings: GuitarStrings,
    /// How the strings are struck; by default none: a pick on steel, a
    /// finger on nylon.
    pub attack: Option<GuitarAttack>,
}

impl Guitar {
    pub fn strings(self, strings: GuitarStrings) -> Guitar {
        Guitar { strings, ..self }
    }

    pub fn attack(self, attack: GuitarAttack) -> Guitar {
        Guitar {
            attack: Some(attack),
            ..self
        }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GuitarStrings {
    #[default]
    Steel,
    Nylon,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuitarAttack {
    Pick,
    Finger,
}

impl Instrument {
    /// This instrument without its options.
    pub fn kind(&self) -> InstrumentKind {
        match self {
            Instrument::PlainTone(_) => InstrumentKind::PlainTone,
            Instrument::Piano(_) => InstrumentKind::Piano,
            Instrument::Harp(_) => InstrumentKind::Harp,
            Instrument::Harpsichord(_) => InstrumentKind::Harpsichord,
            Instrument::Guitar(_) => InstrumentKind::Guitar,
            Instrument::Flute(_) => InstrumentKind::Flute,
            Instrument::Clarinet(_) => InstrumentKind::Clarinet,
        }
    }

    /// Whether this build renders `what` on this instrument. An
    /// instrument not ported yet supports nothing.
    pub fn supports(&self, what: Capability) -> bool {
        matches!(
            (self.kind(), what),
            (InstrumentKind::PlainTone, Capability::Note)
        )
    }
}

/// Revision of each model: raised whenever its output changes, so that
/// sounds kept by a caller are keyed by it. 0 for a model this build does
/// not render yet.
pub fn revision(instrument: InstrumentKind) -> u32 {
    match instrument {
        InstrumentKind::PlainTone => 1,
        InstrumentKind::Piano
        | InstrumentKind::Harp
        | InstrumentKind::Harpsichord
        | InstrumentKind::Guitar
        | InstrumentKind::Flute
        | InstrumentKind::Clarinet => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_only_the_plain_tone_so_far() {
        let all = [
            (
                Instrument::PlainTone(PlainTone::default()),
                InstrumentKind::PlainTone,
            ),
            (Instrument::Piano(Piano::default()), InstrumentKind::Piano),
            (Instrument::Harp(Harp::default()), InstrumentKind::Harp),
            (
                Instrument::Harpsichord(Harpsichord::default()),
                InstrumentKind::Harpsichord,
            ),
            (
                Instrument::Guitar(Guitar::default()),
                InstrumentKind::Guitar,
            ),
            (Instrument::Flute(Flute::default()), InstrumentKind::Flute),
            (
                Instrument::Clarinet(Clarinet::default()),
                InstrumentKind::Clarinet,
            ),
        ];
        let capabilities = [
            Capability::Note,
            Capability::Run,
            Capability::Chord,
            Capability::Tongued,
            Capability::Slur,
        ];
        for (instrument, kind) in all {
            assert_eq!(instrument.kind(), kind);
            let plain_tone = kind == InstrumentKind::PlainTone;
            assert_eq!(revision(kind), u32::from(plain_tone), "{kind:?}");
            for what in capabilities {
                let note = plain_tone && what == Capability::Note;
                assert_eq!(instrument.supports(what), note, "{kind:?} {what:?}");
            }
        }
    }

    #[test]
    fn sets_options() {
        assert_eq!(
            Flute::default().kind(FluteKind::Alto).kind,
            Some(FluteKind::Alto)
        );
        let guitar = Guitar::default()
            .attack(GuitarAttack::Finger)
            .strings(GuitarStrings::Nylon);
        assert_eq!(
            (guitar.strings, guitar.attack),
            (GuitarStrings::Nylon, Some(GuitarAttack::Finger))
        );
    }
}
