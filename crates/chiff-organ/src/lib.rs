//! The organ's stops for chiff: the voices of its pipes and the levels of
//! its ranks, measured on recordings of organs (see `CREDITS.md`). Code
//! MIT, data (`data/`) and `tests/planner.txt` CC BY-SA 4.0: using this
//! package means crediting [`CREDITS`] and sharing these data files, and anything adapted from them, under CC BY-SA 4.0.
//!
//! ```
//! use chiff::{Instrument, Micros, Note, Organ, Registration, Renderer, Sound};
//!
//! let mut renderer = Renderer::new(48_000)?.with_data(chiff_organ::data());
//! let organ = Organ::default().registration(Registration::BRIGHT);
//! let c4 = Note::new(Instrument::Organ(organ), 261.63, Micros(500_000));
//! let samples = renderer.render(&Sound::Note(c4))?;
//! // Held for half a second; then its pipes close.
//! assert_eq!(samples.held, 24_000);
//! assert_eq!(samples.samples.len(), 27_840);
//! # Ok::<(), chiff::Error>(())
//! ```

#[path = "../data/swell.rs"]
mod swell;

include!(concat!(env!("OUT_DIR"), "/stops.rs"));

/// The data holding [`STOPS`], for `chiff::Renderer::with_data`.
pub fn data() -> chiff::Data {
    chiff::Data::default().organ(&STOPS)
}

/// The recordings the stops are measured on, as [`STOPS`] gives them.
pub const CREDITS: &[chiff::Credit] = &[
    chiff::Credit::new(
        "Piteå School of Music organ, sample set",
        "Lars Palo, Graham Goode and Panos Ghekas",
        "CC BY-SA 2.5 SE",
        "https://familjenpalo.se/vpo/download/",
        "the Principal 8′ (and the ranks voiced as it), the Trumpet 8′, the Oboe 8′, \
         the reeds' levels against the Principal, the chiff",
    ),
    chiff::Credit::new(
        "Versilian Community Sample Library",
        "Simon Dalzell, Versilian Studios",
        "CC0",
        "https://github.com/sgossner/VCSL",
        "the Gedackt 8′ (pipe organ, quiet, and Renaissance 8ft)",
    ),
    chiff::Credit::new(
        "Silbermann Brüstungspositiv, Virtual Acoustic Object",
        "Dominik Ukolov, Musikinstrumentenmuseum der Universität Leipzig",
        "CC BY-SA 4.0",
        "https://zenodo.org/records/22151507",
        "the Gedackt 8′",
    ),
    chiff::Credit::new(
        "Cuntz Positiv, Virtual Acoustic Object",
        "Dominik Ukolov, Musikinstrumentenmuseum der Universität Leipzig",
        "CC BY-SA 4.0",
        "https://zenodo.org/records/22151203",
        "the Gedackt 8′",
    ),
    chiff::Credit::new(
        "Swellbox modeling, recordings of three organs",
        "Lars Palo",
        "CC BY-SA 2.5 SE",
        "https://familjenpalo.se/vpo/swellbox-modeling/",
        "the swell box",
    ),
];
