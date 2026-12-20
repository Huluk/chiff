use core::ops::RangeInclusive;

use crate::math::pow;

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

/// The plain tone. No options yet. Renders pitches below half the sample
/// rate.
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
    /// Which kinds play the notes: by default [`FluteSound::Blend`], the
    /// kinds blended by pitch as fitted; [`FluteSound::Only`] plays every
    /// note by one kind, whatever its pitch. [`FluteKind::range`] gives
    /// each kind's range as fitted.
    pub sound: FluteSound,
}

impl Flute {
    /// The notes played as `sound` says: [`FluteSound::Blend`], the
    /// default, blends the kinds by pitch as fitted;
    /// `FluteSound::Only(kind)` plays every note by `kind` alone,
    /// also outside its range as fitted ([`FluteKind::range`]).
    pub fn sound(self, sound: FluteSound) -> Flute {
        Flute { sound }
    }
}

/// Which kinds of flute play the notes.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FluteSound {
    /// The kinds blended by pitch, as fitted.
    #[default]
    Blend,
    /// Every note played by this kind alone, whatever its pitch.
    Only(FluteKind),
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FluteKind {
    Bass,
    Alto,
    Concert,
    Piccolo,
}

impl FluteKind {
    /// The kind's playing range as fitted, from its lowest to its highest
    /// note in Hz at A4 = 440 Hz: the range of the recordings it was
    /// fitted to (Tontreffer's `FluteKind.range`, `lib/synth/flute.dart`):
    /// the bass flute C3 to B4 and the alto G3 to B4 (University of Iowa),
    /// the concert flute B3 to B6 (Iowa), the piccolo D5 to A♯7 sounding
    /// (good-sounds). A caller choosing a kind per note can test its
    /// pitch against these.
    pub fn range(self) -> RangeInclusive<f64> {
        let (lowest, highest) = match self {
            FluteKind::Bass => (48, 71),
            FluteKind::Alto => (55, 71),
            FluteKind::Concert => (59, 95),
            FluteKind::Piccolo => (74, 106),
        };
        hz_of(lowest)..=hz_of(highest)
    }
}

/// MIDI note `note` in Hz at A4 = 440 Hz.
fn hz_of(note: i32) -> f64 {
    440.0 * pow(2.0, f64::from(note - 69) / 12.0)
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
    fn gives_the_flute_kinds_ranges_as_fitted() {
        let ranges = [
            (FluteKind::Bass, 130.81, 493.88),
            (FluteKind::Alto, 196.0, 493.88),
            (FluteKind::Concert, 246.94, 1975.53),
            (FluteKind::Piccolo, 587.33, 3729.31),
        ];
        for (kind, lowest, highest) in ranges {
            let range = kind.range();
            assert!((range.start() - lowest).abs() < 0.005, "{kind:?}");
            assert!((range.end() - highest).abs() < 0.005, "{kind:?}");
        }
    }

    #[test]
    fn sets_options() {
        assert_eq!(Flute::default().sound, FluteSound::Blend);
        assert_eq!(
            Flute::default()
                .sound(FluteSound::Only(FluteKind::Alto))
                .sound,
            FluteSound::Only(FluteKind::Alto)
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
