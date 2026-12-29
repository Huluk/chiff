//! Reads MIDI files into tracks for [`chiff`] to play.
//!
//! [`read`] takes the bytes of a standard MIDI file and gives its
//! [`MidiFile`]: a [`MidiPart`] for each instrument, its notes in µs, and
//! where the bars start. [`MidiPart::track`] makes one a [`chiff::Track`], to
//! change or to plan as any other. A [`LiveInput`] reads what a keyboard sends
//! while it is played. Like chiff it opens no files and no devices.
//!
//! ```
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! # let bytes = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0c\
//! #     \0\x90\x3c\x50\x60\x80\x3c\0\0\xff\x2f\0";
//! use chiff::{Part, Session, Timeline};
//!
//! let file = chiff_midi::read(bytes)?;
//! let session = Session::new(48_000)?;
//! let mut timeline = Timeline::new(48_000)?;
//! for part in &file.parts {
//!     // Of General MIDI's 128 instruments chiff has a few; for the others
//!     // the choice is the caller's.
//!     match part.instrument() {
//!         Some(instrument) => timeline.add(Part::track(&session, &part.track(instrument))?)?,
//!         None => eprintln!("no instrument for program {}", part.program),
//!     }
//! }
//! assert_eq!(timeline.held() - timeline.lead_in(), 24_000);
//! # Ok(())
//! # }
//! ```
//!
//! What is read and what is left out is in the
//! [README](https://github.com/Huluk/chiff/blob/main/crates/chiff-midi/README.md).

mod error;
mod events;
mod file;
mod general;
mod live;
mod part;

pub use error::Error;
pub use file::{Metre, MidiFile, read};
pub use live::LiveInput;
pub use part::{MidiNote, MidiPart};
