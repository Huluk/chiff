//! Tuning chiff's constants to recordings. Not published; unstable.
//!
//! - [`manifest`]: one TSV per corpus (source, licence, files, checksums,
//!   splits);
//! - [`cache`] and [`fetch`]: the local copy of the data, outside the
//!   repository's history, checked file by file;
//! - [`provenance`]: which rows each stage sees and what may be written;
//! - [`inputs`]: a recipe's written-down choices;
//! - [`least_squares`]: a model fitted to measurements;
//! - [`measure`]: audio in, pitch, harmonics and held notes;
//! - [`recipe`]: the stages measure, fit, emit, check and report;
//! - [`score`]: lines of music in LilyPond's notation;
//! - [`spectrogram`]: spectrograms and comparison sheets as PNG;
//! - [`verify`]: chiff's sounds checked note by note.

pub mod cache;
pub mod fetch;
pub mod inputs;
pub mod least_squares;
pub mod manifest;
pub mod measure;
pub mod play;
pub mod provenance;
pub mod recipe;
pub mod score;
pub mod spectrogram;
pub mod verify;

use std::fmt;
use std::path::{Path, PathBuf};

/// What went wrong, for a person to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl Error {
    /// An error with `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Error(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}

/// The result of this crate's operations.
pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn fail<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::new(message))
}

pub(crate) fn io_at(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |e| Error::new(format!("{}: {e}", path.display()))
}

/// The repository this crate was built in; manifests live in its
/// `tuning/data/`, inputs in `tuning/<recipe>/`.
#[derive(Debug, Clone)]
pub struct Workspace {
    /// The repository's root.
    pub root: PathBuf,
    /// The data cache.
    pub cache: cache::Cache,
}

impl Workspace {
    /// The workspace this crate belongs to, with the cache from
    /// `$CHIFF_TUNE_DATA` or else `data/` at its root.
    pub fn here() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let root = root.canonicalize().unwrap_or(root);
        let cache = cache::Cache::from_env(&root);
        Workspace { root, cache }
    }

    /// The manifest of `corpus`: a path when it ends in `.tsv`, else the
    /// corpus's file in `tuning/data/`.
    pub fn manifest_path(&self, corpus: &str) -> PathBuf {
        if corpus.ends_with(".tsv") {
            PathBuf::from(corpus)
        } else {
            self.root.join("tuning/data").join(format!("{corpus}.tsv"))
        }
    }

    /// Reads the manifest of `corpus` (see [`Self::manifest_path`]).
    pub fn manifest(&self, corpus: &str) -> Result<manifest::Manifest> {
        manifest::Manifest::load(&self.manifest_path(corpus))
    }
}
