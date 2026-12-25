//! Keys and chords, as a caller gives them.

use chiff::Micros;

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

impl Mode {
    /// The notes of its scale above the tonic, in semitones; minor has both
    /// its sevenths.
    pub(crate) fn scale(self) -> &'static [u8] {
        match self {
            Mode::Major => &[0, 2, 4, 5, 7, 9, 11],
            Mode::Minor => &[0, 2, 3, 5, 7, 8, 10, 11],
            Mode::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Mode::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
        }
    }
}

/// A chord: its root and its kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    /// The pitch class of the root, 0 to 11 from C to B; one above counts as
    /// octaves higher.
    pub root: u8,
    pub kind: ChordKind,
}

impl Chord {
    pub fn new(root: u8, kind: ChordKind) -> Chord {
        Chord { root, kind }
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
}

/// The notes of a chord above its root, in semitones: root, third, fifth and
/// what comes on top, the sixth, the seventh or the octave.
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
        }
    }
}

/// What is known of a piece's harmony; the default is nothing.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Harmony {
    /// The key of the whole piece.
    pub key: Option<Key>,
    /// The chords, each from its start until the next one's, the last to the
    /// end. Before the first there is none.
    pub chords: Option<Vec<(Micros, Chord)>>,
}

impl Harmony {
    /// The key of the whole piece.
    pub fn key(self, key: Key) -> Harmony {
        Harmony {
            key: Some(key),
            ..self
        }
    }

    /// The chords, each with its start.
    pub fn chords(self, chords: Vec<(Micros, Chord)>) -> Harmony {
        Harmony {
            chords: Some(chords),
            ..self
        }
    }
}
