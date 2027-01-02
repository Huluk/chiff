//! The ways to play that a caller chooses from.

use crate::{HarpKind, Instrument, InstrumentKind};

/// How a left hand plays its chords ([`left_hand()`](crate::arrange::left_hand())).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Figure {
    /// Broken, upwards from the bass and back, a note for each division of
    /// a beat, which rings on until the chord changes, on an organ until the
    /// next note.
    #[default]
    Broken,
    /// The bass on the first beat, the chord on the others. The bass rings
    /// on until the chord changes, on an organ for its beat.
    BassAndChords,
    /// Struck together and held until the chord changes.
    Held,
    /// In three voices, bass, tenor and alto, as in a hymn: held until the
    /// chord changes and led to the next by small steps. An organ's bass is
    /// the pedal's.
    Hymn,
    /// A bass line alone, a note a beat and two on the last beat of a bar
    /// and before the last chord, in a compound metre one for each division.
    MovingBass,
    /// Root, fifth and octave, one after another, never a third: the open
    /// chords of a folk harp, which go with a tune in any mode and need no
    /// string retuned. They rise at the start of the chord, in a bar of
    /// three beats a note a beat; from then on a fifth or an octave a beat.
    /// Each rings on until the chord changes, on an organ until the next
    /// note; the last chord is open too.
    OpenFifths,
    /// An open chord where the chord changes, root, fifth and tenth, the bass on
    /// the beat and the others rolled after it, let ring under the tune. Where
    /// the tune holds a note, at the end of a phrase above all, a figure rises
    /// through the chord into the next: root, second, third, fifth and on.
    OpenChords,
    /// As [`Figure::OpenChords`], with close chords in the octave under the tune
    /// and the figure from the start of each note held.
    Rising,
    /// The bass on the first beat of a bar, or of half a bar, with the chord
    /// rolled over it, and its fifth and octave together, softer, on the last.
    StrongAndWeak,
}

impl Figure {
    /// The figure that suits `instrument`: a hymn on the organ, whose notes
    /// do not fade, a moving bass on the harpsichord, strong and weak beats
    /// on the folk harp, open chords on the concert harp, else a broken chord.
    pub fn usual(instrument: &Instrument) -> Figure {
        match instrument.kind() {
            InstrumentKind::Organ => Figure::Hymn,
            InstrumentKind::Harpsichord => Figure::MovingBass,
            InstrumentKind::Harp => match instrument {
                Instrument::Harp(harp) if harp.kind == HarpKind::Folk => Figure::StrongAndWeak,
                _ => Figure::OpenChords,
            },
            _ => Figure::Broken,
        }
    }
}

/// What a right hand adds under its melody ([`right_hand()`](crate::arrange::right_hand())).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RightFigure {
    /// One or two notes under many of the melody's, as long as these and at most an octave
    /// under them, at least 9 dB softer: a piano's alone.
    Fuller {
        /// How many, from 0, none, to 1, two under nearly every note; more than 1 counts
        /// as 1, less than 0 and NaN as 0. At 0.5 there are about as many as in the songs
        /// of 19th-century composers: more on beats and long notes, fewer on quick ones,
        /// and the same number for a while.
        amount: f64,
    },
    /// A voice a third or a sixth under each note, as in a duet.
    SecondVoice,
    /// One that runs on under the notes of the melody with a motif that returns, as
    /// in the chorale preludes of Bach's Orgelbüchlein: up to four notes to a slow beat,
    /// two to a quick one.
    MovingVoice,
    /// One that is held over where it can be against the next chord or note, to
    /// resolve a step down, by the rules G. H. Stölzel gave for it. How often depends
    /// on the chords: it needs one that changes on a beat.
    Suspensions,
    /// Notes of the chord struck one after another where the melody holds, and left to
    /// ring, as F. Couperin recommends for the harpsichord: its strings die away.
    LuteStyle,
}

impl RightFigure {
    /// The figure that suits `instrument`: a piano's notes under the melody, at an amount
    /// of 0.5, the harpsichord's lute style, else a second voice.
    pub fn usual(instrument: &Instrument) -> RightFigure {
        match instrument.kind() {
            InstrumentKind::Piano => RightFigure::Fuller { amount: 0.5 },
            InstrumentKind::Harpsichord => RightFigure::LuteStyle,
            _ => RightFigure::SecondVoice,
        }
    }
}

/// Which ornaments [`ornaments()`](crate::arrange::ornaments()) adds, and where.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum OrnamentStyle {
    /// Trills and mordents where composers of the 18th century wrote them:
    /// trills most on dotted and long notes that step down after.
    #[default]
    Classical,
    /// Cuts, strikes and rolls, as in Irish music: cuts most on beats and
    /// between notes of one pitch, rolls on notes of a beat or more.
    Folk,
    /// Trills that close a phrase, with their two last notes, long notes leaned
    /// on, and now and then a half trill, a mordent or a turn, chosen over the
    /// whole tune after the flute book of J. J. Quantz (1752). Notes are leaned
    /// on only where their chords are heard: over a left hand, or with a harmony
    /// given.
    Galant,
    /// As an organist plays a hymn that is sung: the tune is plain, and short runs lead
    /// from the last note of a line into the next, where that note is long enough.
    /// After J. Adlung (1758), J. S. Petri (1782) and J. H. Knecht (1795).
    Hymn,
    /// As an organist plays a hymn tune alone, on a stop of its own over softer voices:
    /// its long notes break into runs, with mordents, notes leaned on and trills that
    /// close the lines. At an amount of 1 there are as many as in chorale preludes of
    /// Buxtehude and Bach. For a slow tune.
    Coloured,
    /// Shakes where a phrase closes, second voices, chords at its start and
    /// end, now and then a note struck up to or leaned on, after the advice of
    /// the harpist Andrew Lawrence-King. An amount of 0.33 is recommended.
    Harp,
    /// Trills where the tune comes down and where phrases close, mordents where it goes up,
    /// and notes leaned on, from below with a mordent, chosen over the whole tune. At an
    /// amount of 0.5 there are as many as in pieces of J.-Ph. Rameau and J. S. Bach, at 1
    /// as in those of F. Couperin. A left hand with a line of its own gets mordents where it
    /// leaps up and trills where it steps down. Notes are leaned on only where their chords
    /// are heard, as in [`OrnamentStyle::Galant`].
    Harpsichord,
}

impl OrnamentStyle {
    /// The style that suits `instrument`: a harpist's on both harps, galant on the
    /// flute, the clarinet and the cello, a hymn's on the organ, a harpsichordist's on
    /// the harpsichord, else classical.
    pub fn usual(instrument: &Instrument) -> OrnamentStyle {
        match instrument.kind() {
            InstrumentKind::Harp => OrnamentStyle::Harp,
            InstrumentKind::Flute
            | InstrumentKind::Clarinet
            | InstrumentKind::Cello
            | InstrumentKind::PluckedCello => OrnamentStyle::Galant,
            InstrumentKind::Organ => OrnamentStyle::Hymn,
            InstrumentKind::Harpsichord => OrnamentStyle::Harpsichord,
            _ => OrnamentStyle::Classical,
        }
    }
}
