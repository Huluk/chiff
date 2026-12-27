//! The local copy of the data: `$CHIFF_TUNE_DATA`, else `data/` at the
//! repository's root (ignored by git).
//!
//! - `raw/<corpus>/`: the files as listed in the corpus's manifest;
//! - `measured/<recipe>/`: stage outputs and reports;
//! - `private/<recipe>/`: fits per person, never written elsewhere;
//! - `incoming/<corpus>/`: downloads until they are checked.

use crate::manifest::{Manifest, Row};
use crate::{Result, fail, io_at};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The data cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cache {
    /// Its folder.
    pub root: PathBuf,
}

impl Cache {
    /// The cache at `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Cache { root: root.into() }
    }

    /// `$CHIFF_TUNE_DATA` if set, else `data/` in `workspace`.
    pub fn from_env(workspace: &Path) -> Self {
        match std::env::var_os("CHIFF_TUNE_DATA") {
            Some(dir) if !dir.is_empty() => Cache::new(dir),
            _ => Cache::new(workspace.join("data")),
        }
    }

    /// The copy of `corpus`.
    pub fn raw(&self, corpus: &str) -> PathBuf {
        self.root.join("raw").join(corpus)
    }

    /// The copy of `row` of `corpus`.
    pub fn file(&self, corpus: &str, row: &Row) -> PathBuf {
        self.raw(corpus).join(&row.path)
    }

    /// The stage outputs of `recipe`.
    pub fn measured(&self, recipe: &str) -> PathBuf {
        self.root.join("measured").join(recipe)
    }

    /// The fits per person of `recipe`.
    pub fn private(&self, recipe: &str) -> PathBuf {
        self.root.join("private").join(recipe)
    }

    pub(crate) fn incoming(&self, corpus: &str) -> PathBuf {
        self.root.join("incoming").join(corpus)
    }
}

/// The sha256 of the file at `path`, lowercase hex.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).map_err(io_at(path))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let n = file.read(&mut buffer).map_err(io_at(path))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hex(&hash.finalize()))
}

/// The SHA-256 of `bytes`, in hexadecimal.
pub fn sha256_bytes(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// How a file compares with its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Size and sha256 as listed.
    Ok,
    /// No file there.
    Missing,
    /// Another size or sha256, or not a plain file.
    Differs,
}

/// How the file at `path` compares with `row`; links are not followed.
pub fn compare(path: &Path, row: &Row) -> Result<State> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(State::Missing),
        Err(e) => return Err(io_at(path)(e)),
    };
    if !meta.is_file() || meta.len() != row.bytes || sha256_file(path)? != row.sha256 {
        return Ok(State::Differs);
    }
    Ok(State::Ok)
}

/// The rows of a corpus by their state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// Rows in place.
    pub ok: usize,
    /// Paths with no file.
    pub missing: Vec<String>,
    /// Paths whose file differs.
    pub differs: Vec<String>,
}

impl Status {
    fn add(&mut self, state: State, row: &Row) {
        match state {
            State::Ok => self.ok += 1,
            State::Missing => self.missing.push(row.path.clone()),
            State::Differs => self.differs.push(row.path.clone()),
        }
    }

    /// Whether every row is in place.
    pub fn complete(&self) -> bool {
        self.missing.is_empty() && self.differs.is_empty()
    }

    /// One line for a person.
    pub fn summary(&self) -> String {
        let mut s = format!(
            "{} in place, {} missing, {} differ",
            self.ok,
            self.missing.len(),
            self.differs.len()
        );
        if let Some(p) = self.differs.first().or(self.missing.first()) {
            s += &format!(" (first: {p})");
        }
        s
    }
}

/// The state of each row of `manifest` in `cache`.
pub fn status(cache: &Cache, manifest: &Manifest) -> Result<Status> {
    let mut status = Status::default();
    for row in &manifest.rows {
        status.add(compare(&cache.file(&manifest.corpus, row), row)?, row);
    }
    Ok(status)
}

/// Fails unless the copy of each of `rows` is as listed.
pub fn verify<'a>(
    cache: &Cache,
    manifest: &Manifest,
    rows: impl IntoIterator<Item = &'a Row>,
) -> Result<()> {
    for row in rows {
        let path = cache.file(&manifest.corpus, row);
        match compare(&path, row)? {
            State::Ok => {}
            State::Missing => {
                return fail(format!(
                    "{}: missing; fetch or adopt {}",
                    path.display(),
                    manifest.corpus
                ));
            }
            State::Differs => {
                return fail(format!(
                    "{}: not as in the manifest of {}",
                    path.display(),
                    manifest.corpus
                ));
            }
        }
    }
    Ok(())
}

/// Hard-links the files of an existing copy at `dir` into the cache,
/// each checked against its row first; rows whose file is missing there or
/// differs are left out and listed. `dir` and the cache must be on one
/// volume.
pub fn adopt(cache: &Cache, manifest: &Manifest, dir: &Path) -> Result<Status> {
    let mut status = Status::default();
    for row in &manifest.rows {
        let dest = cache.file(&manifest.corpus, row);
        if compare(&dest, row)? == State::Ok {
            status.ok += 1;
            continue;
        }
        let source = dir.join(&row.path);
        let state = compare(&source, row)?;
        if state == State::Ok {
            if fs::symlink_metadata(&dest).is_ok() {
                fs::remove_file(&dest).map_err(io_at(&dest))?;
            }
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(io_at(parent))?;
            }
            fs::hard_link(&source, &dest).map_err(io_at(&dest))?;
        }
        status.add(state, row);
    }
    Ok(status)
}

/// Every plain file under `dir` as `(path, sha256, bytes)`, sorted by
/// path, for writing a manifest; links and hidden files (names from `.`)
/// are left out. A name a manifest cannot list (not UTF-8, with a tab,
/// a line break, `:` or `\\`) is refused.
pub fn scan(dir: &Path) -> Result<Vec<(String, String, u64)>> {
    let mut found = Vec::new();
    let mut stack = vec![String::new()];
    while let Some(rel) = stack.pop() {
        let here = dir.join(&rel);
        for entry in fs::read_dir(&here).map_err(io_at(&here))? {
            let entry = entry.map_err(io_at(&here))?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return fail(format!("{}: name is not UTF-8", entry.path().display()));
            };
            if name.starts_with('.') {
                continue;
            }
            let path = format!("{rel}{name}");
            crate::manifest::check_path(&path)?;
            let meta = fs::symlink_metadata(entry.path()).map_err(io_at(&entry.path()))?;
            if meta.is_dir() {
                stack.push(path + "/");
            } else if meta.is_file() {
                found.push((path, sha256_file(&entry.path())?, meta.len()));
            }
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh, empty folder for a test.
    pub(crate) fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("chiff-tune-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The manifest of corpus `toy` listing `files` (path, content,
    /// singer, split).
    pub(crate) fn manifest_text(files: &[(&str, &[u8], &str, &str)]) -> String {
        let mut text = crate::manifest::tests::text(&[]);
        for (path, bytes, singer, split) in files {
            text += &format!(
                "{path}\t{}\t{}\t-\t{singer}\t{split}\t\n",
                sha256_bytes(bytes),
                bytes.len()
            );
        }
        text
    }

    pub(crate) fn manifest_of(files: &[(&str, &[u8], &str, &str)]) -> Manifest {
        Manifest::parse(&manifest_text(files)).unwrap()
    }

    #[test]
    fn sha256_as_published() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn adopts_checked_files_by_hard_link() {
        let dir = scratch("adopt");
        let copy = dir.join("copy");
        fs::create_dir_all(copy.join("a")).unwrap();
        fs::write(copy.join("a/x.wav"), b"x").unwrap();
        fs::write(copy.join("y.wav"), b"not y").unwrap();
        let m = manifest_of(&[
            ("a/x.wav", b"x", "-", "-"),
            ("y.wav", b"y", "-", "-"),
            ("z.wav", b"z", "-", "-"),
        ]);
        let cache = Cache::new(dir.join("cache"));
        let status = adopt(&cache, &m, &copy).unwrap();
        assert_eq!(
            (status.ok, status.differs.len(), status.missing.len()),
            (1, 1, 1)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let linked = cache.file("toy", &m.rows[0]);
            assert_eq!(
                fs::metadata(&linked).unwrap().ino(),
                fs::metadata(copy.join("a/x.wav")).unwrap().ino()
            );
        }
        assert!(verify(&cache, &m, &m.rows[..1]).is_ok());
        assert!(verify(&cache, &m, &m.rows[1..2]).is_err());
        fs::write(copy.join("a/x.wav"), b"changed").unwrap();
        assert!(verify(&cache, &m, &m.rows[..1]).is_err());
        assert_eq!(scan(&copy).unwrap()[0].0, "a/x.wav");
        assert!(crate::manifest::check_path("a/t\tb.wav").is_err());
        // Windows has no files of such names.
        #[cfg(unix)]
        {
            fs::write(copy.join("a/t\tb.wav"), b"t").unwrap();
            assert!(scan(&copy).is_err());
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
