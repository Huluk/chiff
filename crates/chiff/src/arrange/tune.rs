//! A tune as a score writes it, before it has a tempo or an instrument.

/// A tune as a score writes it, one note at a time, for
/// [`chords()`](crate::arrange::chords()), [`key()`](crate::arrange::key()) and
/// [`downbeat()`](crate::arrange::downbeat()). Its times are ticks from its
/// start.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tune {
    /// In order, none starting before the end of the one before it.
    pub notes: Vec<TuneNote>,
    /// Ticks of a quarter note: a multiple of 4, at most 2^20.
    pub quarter: i64,
    /// Where the tune ends, with any rest after its last note, whose end it is
    /// if not given.
    pub end: Option<i64>,
    /// The key signature, if it has one: its sharps, or its flats below 0, at most
    /// 7. [`key()`](crate::arrange::key()) alone goes by it.
    pub signature: Option<i8>,
    pub metre: Metre,
    /// A bar line: 0, or the first after an upbeat, as
    /// [`downbeat()`](crate::arrange::downbeat()) guesses it.
    pub downbeat: i64,
    /// Where the metre changes, in order. Bars as long go on, others start anew
    /// there.
    pub metre_changes: Vec<(i64, Metre)>,
    /// Silences outside the bars, as between two verses: where each starts and
    /// how long it is.
    pub caesuras: Vec<(i64, i64)>,
    /// Set for chant, which has no bars: nothing of them is read then.
    pub chant: Option<Chant>,
}

impl Tune {
    /// A tune in 4/4 from tick 0 on.
    pub fn new(notes: Vec<TuneNote>, quarter: i64) -> Tune {
        Tune {
            notes,
            quarter,
            end: None,
            signature: None,
            metre: Metre::default(),
            downbeat: 0,
            metre_changes: Vec::new(),
            caesuras: Vec::new(),
            chant: None,
        }
    }

    pub fn end(self, end: i64) -> Tune {
        Tune {
            end: Some(end),
            ..self
        }
    }

    pub fn signature(self, signature: i8) -> Tune {
        Tune {
            signature: Some(signature),
            ..self
        }
    }

    pub fn metre(self, metre: Metre) -> Tune {
        Tune { metre, ..self }
    }

    pub fn downbeat(self, downbeat: i64) -> Tune {
        Tune { downbeat, ..self }
    }

    pub fn metre_changes(self, metre_changes: Vec<(i64, Metre)>) -> Tune {
        Tune {
            metre_changes,
            ..self
        }
    }

    pub fn caesuras(self, caesuras: Vec<(i64, i64)>) -> Tune {
        Tune { caesuras, ..self }
    }

    pub fn chant(self, chant: Chant) -> Tune {
        Tune {
            chant: Some(chant),
            ..self
        }
    }
}

/// A note of a [`Tune`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TuneNote {
    /// As a MIDI note.
    pub key: u8,
    pub start: i64,
    pub length: i64,
    /// Whether a phrase ends with it; the last note of a tune ends one anyway.
    pub phrase_end: bool,
}

impl TuneNote {
    pub fn new(key: u8, start: i64, length: i64) -> TuneNote {
        TuneNote {
            key,
            start,
            length,
            phrase_end: false,
        }
    }

    /// The same note at the end of a phrase.
    pub fn phrase_end(self) -> TuneNote {
        TuneNote {
            phrase_end: true,
            ..self
        }
    }

    pub(crate) fn end(&self) -> i64 {
        self.start + self.length
    }
}

/// What is known of a chant.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chant {
    /// Where its neumes start, in any order; a chord changes nowhere else. Not
    /// given, it may at any note.
    pub neumes: Option<Vec<i64>>,
}

impl Chant {
    pub fn neumes(self, neumes: Vec<i64>) -> Chant {
        Chant {
            neumes: Some(neumes),
        }
    }
}

/// A time signature: 6/8 is six beats of an eighth.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Metre {
    pub beats: u32,
    /// Which part of a whole note each beat is.
    pub unit: u32,
}

impl Metre {
    pub fn new(beats: u32, unit: u32) -> Metre {
        Metre { beats, unit }
    }
}

impl Default for Metre {
    /// 4/4.
    fn default() -> Metre {
        Metre::new(4, 4)
    }
}
