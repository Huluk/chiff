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
}

impl Figure {
    /// The figure that suits `instrument`: a hymn on the organ, whose notes
    /// do not fade, a moving bass on the harpsichord, open fifths on the
    /// folk harp, else a broken chord.
    pub fn usual(instrument: &Instrument) -> Figure {
        match instrument.kind() {
            InstrumentKind::Organ => Figure::Hymn,
            InstrumentKind::Harpsichord => Figure::MovingBass,
            InstrumentKind::Harp => match instrument {
                Instrument::Harp(harp) if harp.kind == HarpKind::Folk => Figure::OpenFifths,
                _ => Figure::Broken,
            },
            _ => Figure::Broken,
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
}

impl OrnamentStyle {
    /// The style that suits `instrument`: folk on the folk harp, else
    /// classical.
    pub fn usual(instrument: &Instrument) -> OrnamentStyle {
        match instrument {
            Instrument::Harp(harp) if harp.kind == HarpKind::Folk => OrnamentStyle::Folk,
            _ => OrnamentStyle::Classical,
        }
    }
}
