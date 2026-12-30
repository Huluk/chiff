//! Keys and chords.

use crate::Micros;

/// A key: its tonic and its mode.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    /// The pitch class of the tonic, 0 to 11 from C to B; one above counts as
    /// octaves higher.
    pub tonic: u8,
    pub mode: Mode,
}

impl Key {
    pub fn new(tonic: u8, mode: Mode) -> Key {
        Key { tonic, mode }
    }

    /// Whether each pitch class, from C to B, belongs to the key, as
    /// [`crate::play_ornaments`] takes it. Minor has its minor seventh alone:
    /// for a piece that goes by the leading note, set that instead.
    pub fn scale(self) -> [bool; 12] {
        let steps: [u8; 7] = match self.mode {
            Mode::Major => [0, 2, 4, 5, 7, 9, 11],
            Mode::Minor => [0, 2, 3, 5, 7, 8, 10],
            Mode::Dorian => [0, 2, 3, 5, 7, 9, 10],
            Mode::Mixolydian => [0, 2, 4, 5, 7, 9, 10],
        };
        let mut scale = [false; 12];
        for step in steps {
            scale[usize::from((self.tonic % 12 + step) % 12)] = true;
        }
        scale
    }

    /// Whether a note made up in the key may be of `class`, a pitch class,
    /// without paying for it: a note of [`Key::scale`], in minor the major seventh too.
    pub(crate) fn allows(self, class: u8) -> bool {
        let leading = self.mode == Mode::Minor && class == (self.tonic % 12 + 11) % 12;
        leading || self.scale()[usize::from(class)]
    }
}

/// The mode of a [`Key`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    Major,
    Minor,
    /// Minor with a major sixth.
    Dorian,
    /// Major with a minor seventh.
    Mixolydian,
}

/// A chord: its root, its kind and, where that is not the root, its lowest note.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    /// The pitch class of the root, 0 to 11 from C to B; one above counts as
    /// octaves higher.
    pub root: u8,
    pub kind: ChordKind,
    /// The pitch class of the lowest note where that is not the root, as F♯ in D/F♯,
    /// counted as the root: a note of the chord or any other.
    /// [`strums()`](crate::arrange::strums()), [`grip()`](crate::arrange::grip()) and
    /// [`voicings()`](crate::arrange::voicings()) play it. The hands and
    /// [`fingerstyle()`](crate::arrange::fingerstyle()) write basses of their own and
    /// do not look at it.
    pub bass: Option<u8>,
}

impl Chord {
    pub fn new(root: u8, kind: ChordKind) -> Chord {
        Chord {
            root,
            kind,
            bass: None,
        }
    }

    /// The chord over another lowest note than its root:
    /// `Chord::new(2, ChordKind::Major).bass(6)` is D/F♯.
    pub fn bass(self, bass: u8) -> Chord {
        Chord {
            bass: Some(bass),
            ..self
        }
    }

    /// The pitch class of its lowest note.
    pub(crate) fn lowest(self) -> u8 {
        self.bass.unwrap_or(self.root) % 12
    }
}

/// Which notes a [`Chord`] has above its root.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChordKind {
    Major,
    Minor,
    /// A major triad with a minor seventh, as C7.
    Seventh,
    /// A minor triad with a minor seventh, as Cm7.
    MinorSeventh,
    /// A major triad with a major seventh, as Cmaj7.
    MajorSeventh,
    /// A diminished triad, as C°.
    Diminished,
    /// A major triad with a major sixth, as C6.
    Sixth,
    /// A minor triad with a major sixth, as Cm6.
    MinorSixth,
    /// A diminished triad with a minor seventh, as Cm7♭5.
    HalfDiminished,
    /// A seventh chord with a diminished fifth, as C7♭5.
    SeventhFlatFive,
    /// A major second in place of the third, as Csus2.
    SuspendedSecond,
    /// A fourth in place of the third, as Csus4.
    SuspendedFourth,
    /// A major triad with a major ninth, as Cadd9.
    AddedNinth,
    /// A major triad with an augmented fifth, as C+.
    Augmented,
    /// A diminished triad with a diminished seventh, as C°7.
    DiminishedSeventh,
    /// A seventh chord with a major ninth, as C9.
    Ninth,
    /// A minor seventh chord with a major ninth, as Cm9.
    MinorNinth,
    /// A major seventh chord with a major ninth, as Cmaj9.
    MajorNinth,
}

/// The notes of a chord above its root, in semitones: root, third, fifth and
/// what comes on top, the sixth, the seventh or the octave. What the hands play:
/// a ninth is left out ([`ChordKind::steps`] has it).
pub(crate) type Quality = [u8; 4];

impl ChordKind {
    pub(crate) const fn quality(self) -> Quality {
        match self {
            ChordKind::Major => [0, 4, 7, 12],
            ChordKind::Minor => [0, 3, 7, 12],
            ChordKind::Seventh => [0, 4, 7, 10],
            ChordKind::MinorSeventh => [0, 3, 7, 10],
            ChordKind::MajorSeventh => [0, 4, 7, 11],
            ChordKind::Diminished => [0, 3, 6, 12],
            ChordKind::Sixth => [0, 4, 7, 9],
            ChordKind::MinorSixth => [0, 3, 7, 9],
            ChordKind::HalfDiminished => [0, 3, 6, 10],
            ChordKind::SeventhFlatFive => [0, 4, 6, 10],
            ChordKind::SuspendedSecond => [0, 2, 7, 12],
            ChordKind::SuspendedFourth => [0, 5, 7, 12],
            ChordKind::AddedNinth => [0, 4, 7, 12],
            ChordKind::Augmented => [0, 4, 8, 12],
            ChordKind::DiminishedSeventh => [0, 3, 6, 9],
            ChordKind::Ninth => [0, 4, 7, 10],
            ChordKind::MinorNinth => [0, 3, 7, 10],
            ChordKind::MajorNinth => [0, 4, 7, 11],
        }
    }

    /// All its notes above the root within an octave, rising from the root.
    pub(crate) fn steps(self) -> impl Iterator<Item = u8> {
        let quality = self.quality();
        let ninth = matches!(
            self,
            ChordKind::AddedNinth
                | ChordKind::Ninth
                | ChordKind::MinorNinth
                | ChordKind::MajorNinth
        );
        (0..12).filter(move |step| quality.contains(step) || ninth && *step == 2)
    }

    #[cfg(test)]
    pub(crate) const ALL: [ChordKind; 18] = [
        ChordKind::Major,
        ChordKind::Minor,
        ChordKind::Seventh,
        ChordKind::MinorSeventh,
        ChordKind::MajorSeventh,
        ChordKind::Diminished,
        ChordKind::Sixth,
        ChordKind::MinorSixth,
        ChordKind::HalfDiminished,
        ChordKind::SeventhFlatFive,
        ChordKind::SuspendedSecond,
        ChordKind::SuspendedFourth,
        ChordKind::AddedNinth,
        ChordKind::Augmented,
        ChordKind::DiminishedSeventh,
        ChordKind::Ninth,
        ChordKind::MinorNinth,
        ChordKind::MajorNinth,
    ];
}

/// The harmony of a piece: its key and its chords, as the caller knows them, as
/// [`track_chords()`](crate::arrange::track_chords()) finds them for a track, or as
/// [`chords()`](crate::arrange::chords()) does for a score.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Harmony {
    /// The key of the whole piece.
    pub key: Key,
    /// The chords, each from its start until the next one's, the last to the
    /// end. Before the first there is none.
    pub chords: Vec<(Micros, Chord)>,
}

impl Harmony {
    pub fn new(key: Key, chords: Vec<(Micros, Chord)>) -> Harmony {
        Harmony { key, chords }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_the_scale_of_each_mode() {
        let of = |tonic, mode| {
            let scale = Key::new(tonic, mode).scale();
            (0..12).filter(|&i| scale[i]).collect::<Vec<_>>()
        };
        // All of the white keys.
        for (tonic, mode) in [
            (0, Mode::Major),
            (9, Mode::Minor),
            (2, Mode::Dorian),
            (7, Mode::Mixolydian),
        ] {
            assert_eq!(of(tonic, mode), [0, 2, 4, 5, 7, 9, 11]);
            assert_eq!(of(tonic + 240, mode), of(tonic, mode));
        }
        assert_eq!(of(7, Mode::Major), [0, 2, 4, 6, 7, 9, 11]);
        let minor = Key::new(9, Mode::Minor);
        assert!(minor.allows(8) && minor.allows(7) && !minor.allows(6));
    }
}
