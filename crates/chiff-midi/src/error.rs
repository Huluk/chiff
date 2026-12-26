use std::fmt;

/// Why a file could not be read.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// It does not start as a standard MIDI file does.
    NotMidi,
    /// It ends in the middle of something.
    CutShort,
    /// Something in it is not as the format has it: what, and at which byte.
    Malformed { what: &'static str, at: usize },
    /// Of format 2, tunes independent of each other, or of a later one.
    Format(u16),
    /// It lasts more than a day.
    TooLong,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotMidi => f.write_str("not a MIDI file"),
            Error::CutShort => f.write_str("MIDI file cut short"),
            Error::Malformed { what, at } => write!(f, "MIDI file with {what} at byte {at}"),
            Error::Format(format) => write!(f, "MIDI file of format {format}, not 0 or 1"),
            Error::TooLong => f.write_str("MIDI file of more than a day"),
        }
    }
}

impl std::error::Error for Error {}
