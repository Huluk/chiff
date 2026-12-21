//! A corpus's manifest: where it comes from, its licence and its files.
//!
//! Plain TSV. Head lines `#key<TAB>value`, then the column line
//! `path sha256 bytes url singer split note` and one line per file, at
//! least one:
//!
//! - `path`: inside the corpus, `/`-separated, no `..`;
//! - `sha256`: of the file, lowercase hex; `bytes`: its size;
//! - `url`: `https://` where the file is fetched alone, else `-`;
//! - `singer`: who sings in it, or `-`; a person where the head says
//!   `speakers yes`;
//! - `split`: `train`, `validation`, `test` or `-` (none); where the
//!   singers are people and any row has a split, every row with a singer
//!   has one (so a test singer's extra file cannot reach a fit);
//! - `note`: free text, may be empty.
//!
//! Head keys: `corpus` (as the file's name), `title`, `source`
//! (`https://`), `licence`, `category`, `credit` and `speakers` (`yes`
//! where the singers are people, else `no`) always; `decision` for
//! owner-accepted terms (`YYYY-MM-DD: terms`); `archive` (`https://`) with its
//! `archive_sha256`, its size `archive_bytes` (a download stops past it)
//! and optional `archive_prefix` (the corpus's folder in the archive)
//! where the corpus comes as one zip; and the optional
//! `authors`, `year`, `version`, `licence_url` and `archive_md5` (the
//! publisher's sum, for a person to compare).

use crate::licence::Category;
use crate::{Result, fail, io_at};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

/// A part of a corpus kept apart from the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Split {
    /// Fits learn from it.
    Train,
    /// Reports are given on it.
    Validation,
    /// Left untouched; never fitted to.
    Test,
    /// No split: a corpus without splits, or, in one with splits, a file
    /// no person sings in (a person's file there always has a split).
    /// Fits may use it.
    None,
}

impl Split {
    fn parse(text: &str) -> Result<Self> {
        match text {
            "train" => Ok(Split::Train),
            "validation" => Ok(Split::Validation),
            "test" => Ok(Split::Test),
            "-" => Ok(Split::None),
            _ => fail(format!("unknown split {text:?}")),
        }
    }
}

impl fmt::Display for Split {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Split::Train => "train",
            Split::Validation => "validation",
            Split::Test => "test",
            Split::None => "-",
        })
    }
}

/// One file of a corpus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Inside the corpus, `/`-separated.
    pub path: String,
    /// Lowercase hex.
    pub sha256: String,
    /// The file's size.
    pub bytes: u64,
    /// Where the file is fetched alone.
    pub url: Option<String>,
    /// Who sings in it.
    pub singer: Option<String>,
    /// Its split.
    pub split: Split,
    /// Free text.
    pub note: String,
}

/// Where a corpus that comes as one zip is fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archive {
    /// `https://`.
    pub url: String,
    /// Of the archive, lowercase hex.
    pub sha256: String,
    /// The archive's size.
    pub bytes: u64,
    /// The corpus's folder inside the archive, if any.
    pub prefix: Option<String>,
}

/// A corpus's manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// The corpus's name, as its manifest's file name.
    pub corpus: String,
    /// Its title, for credits and reports.
    pub title: String,
    /// Where it is published.
    pub source: String,
    /// Its licence as published.
    pub licence: String,
    /// What it may feed.
    pub category: Category,
    /// The line a credit gives where a value from it is used.
    pub credit: String,
    /// Whether the singers are people (per-person rules apply).
    pub speakers: bool,
    /// Where it comes as one archive.
    pub archive: Option<Archive>,
    /// Every head line, the ones above included.
    pub head: BTreeMap<String, String>,
    /// Its files.
    pub rows: Vec<Row>,
}

const COLUMNS: &str = "path\tsha256\tbytes\turl\tsinger\tsplit\tnote";

const KEYS: &[&str] = &[
    "corpus",
    "title",
    "authors",
    "year",
    "source",
    "version",
    "licence",
    "licence_url",
    "category",
    "decision",
    "credit",
    "speakers",
    "archive",
    "archive_sha256",
    "archive_bytes",
    "archive_md5",
    "archive_prefix",
];

impl Manifest {
    /// Reads and checks the manifest at `path`; the corpus must be named
    /// as the file.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(io_at(path))?;
        let manifest = Self::parse(&text)
            .map_err(|e| crate::Error::new(format!("{}: {e}", path.display())))?;
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem != manifest.corpus {
            return fail(format!(
                "{}: corpus {:?} is not named as its file",
                path.display(),
                manifest.corpus
            ));
        }
        Ok(manifest)
    }

    /// Reads and checks a manifest's text.
    pub fn parse(text: &str) -> Result<Self> {
        let mut head = BTreeMap::new();
        let mut lines = text.lines().enumerate();
        let mut columns = None;
        for (n, line) in lines.by_ref() {
            if let Some(rest) = line.strip_prefix('#') {
                let Some((key, value)) = rest.split_once('\t') else {
                    return fail(format!("line {}: head line without a tab", n + 1));
                };
                if value.contains('\t') {
                    return fail(format!("line {}: a tab in the value of {key:?}", n + 1));
                }
                if !KEYS.contains(&key) {
                    return fail(format!("line {}: unknown head key {key:?}", n + 1));
                }
                if head
                    .insert(key.to_string(), value.trim().to_string())
                    .is_some()
                {
                    return fail(format!("line {}: head key {key:?} twice", n + 1));
                }
            } else {
                columns = Some((n, line));
                break;
            }
        }
        match columns {
            Some((_, line)) if line == COLUMNS => {}
            Some((n, _)) => return fail(format!("line {}: columns are not {COLUMNS:?}", n + 1)),
            None => return fail("no column line"),
        }
        let mut rows = Vec::new();
        let mut paths = BTreeSet::new();
        for (n, line) in lines {
            let row =
                parse_row(line).map_err(|e| crate::Error::new(format!("line {}: {e}", n + 1)))?;
            if !paths.insert(row.path.clone()) {
                return fail(format!("line {}: {} twice", n + 1, row.path));
            }
            rows.push(row);
        }
        if rows.is_empty() {
            return fail("no rows: a manifest lists at least one file");
        }
        for path in &paths {
            let folder = format!("{path}/");
            if paths
                .range(folder.clone()..)
                .next()
                .is_some_and(|p| p.starts_with(&folder))
            {
                return fail(format!("{path} is a file and a folder"));
            }
        }
        let get = |key: &str| -> Result<String> {
            match head.get(key) {
                Some(v) if !v.is_empty() => Ok(v.clone()),
                _ => fail(format!("head key {key:?} missing")),
            }
        };
        let corpus = get("corpus")?;
        check_corpus(&corpus)?;
        let source = get("source")?;
        check_url(&source)?;
        let licence = get("licence")?;
        if let Some(url) = head.get("licence_url") {
            check_url(url)?;
        }
        let category = Category::parse(
            &get("category")?,
            &licence,
            head.get("decision").map(String::as_str),
        )?;
        let speakers = match head.get("speakers").map(String::as_str) {
            Some("yes") => true,
            Some("no") => false,
            None => return fail("head key \"speakers\" (yes or no) missing"),
            Some(other) => return fail(format!("speakers {other:?} is not yes or no")),
        };
        if speakers && rows.iter().any(|r| r.split != Split::None) {
            let unsplit = rows
                .iter()
                .find(|r| r.singer.is_some() && r.split == Split::None);
            if let Some(r) = unsplit {
                return fail(format!(
                    "{}: singer {} has no split, but the corpus has splits",
                    r.path,
                    r.singer.as_deref().unwrap_or_default()
                ));
            }
        }
        let archive = match head.get("archive") {
            None => None,
            Some(url) => {
                check_url(url)?;
                let sha256 = get("archive_sha256")?;
                check_sha256(&sha256)?;
                let bytes = get("archive_bytes")?;
                let bytes = bytes
                    .parse()
                    .map_err(|_| crate::Error::new(format!("archive_bytes {bytes:?}")))?;
                if let Some(md5) = head.get("archive_md5") {
                    check_hex(md5, 32, "md5")?;
                }
                let prefix = head.get("archive_prefix").cloned();
                if let Some(p) = &prefix {
                    check_path(p)?;
                }
                Some(Archive {
                    url: url.clone(),
                    sha256,
                    bytes,
                    prefix,
                })
            }
        };
        if archive.is_none()
            && [
                "archive_sha256",
                "archive_bytes",
                "archive_md5",
                "archive_prefix",
            ]
            .iter()
            .any(|k| head.contains_key(*k))
        {
            return fail(
                "archive_sha256, archive_bytes, archive_md5 or archive_prefix without archive",
            );
        }
        Ok(Manifest {
            title: get("title")?,
            source,
            credit: get("credit")?,
            corpus,
            licence,
            category,
            speakers,
            archive,
            head,
            rows,
        })
    }

    /// The row of `path`.
    pub fn row(&self, path: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.path == path)
    }
}

fn parse_row(line: &str) -> Result<Row> {
    let cells: Vec<&str> = line.split('\t').collect();
    let [path, sha256, bytes, url, singer, split, note] = cells[..] else {
        return fail(format!("{} cells, not 7", cells.len()));
    };
    check_path(path)?;
    check_sha256(sha256)?;
    let bytes = bytes
        .parse()
        .map_err(|_| crate::Error::new(format!("bytes {bytes:?}")))?;
    if singer.is_empty() {
        return fail("singer empty; \"-\" for none");
    }
    let dash = |s: &str| (s != "-").then(|| s.to_string());
    let url = dash(url);
    if let Some(u) = &url {
        check_url(u)?;
    }
    Ok(Row {
        path: path.to_string(),
        sha256: sha256.to_string(),
        bytes,
        url,
        singer: dash(singer),
        split: Split::parse(split)?,
        note: note.to_string(),
    })
}

/// Refuses a corpus name that is not a plain folder name: lowercase
/// letters, digits, `-` and `.`, starting with a letter or digit.
pub(crate) fn check_corpus(name: &str) -> Result<()> {
    let plain = name.bytes().enumerate().all(|(i, c)| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || (i > 0 && (c == b'-' || c == b'.'))
    });
    if name.is_empty() || !plain {
        return fail(format!(
            "corpus {name:?}: lowercase letters, digits, - and ., from a letter or digit"
        ));
    }
    Ok(())
}

/// Refuses a path that could leave the corpus's folder.
pub(crate) fn check_path(path: &str) -> Result<()> {
    let bad = path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.chars().any(char::is_control)
        || path
            .split('/')
            .any(|c| c.is_empty() || c == "." || c == ".." || c.contains(':'));
    if bad {
        return fail(format!("path {path:?} is not a plain relative path"));
    }
    Ok(())
}

fn check_sha256(text: &str) -> Result<()> {
    check_hex(text, 64, "sha256")
}

fn check_hex(text: &str, len: usize, what: &str) -> Result<()> {
    if text.len() != len
        || !text
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return fail(format!("{what} {text:?} is not {len} lowercase hex digits"));
    }
    Ok(())
}

fn check_url(url: &str) -> Result<()> {
    let host = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next());
    if host.is_none_or(str::is_empty) || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return fail(format!("url {url:?} is not https with a host"));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const ZEROS: &str =
        "0000000000000000000000000000000000000000000000000000000000000000";

    pub(crate) fn text(category: &str, licence: &str, rows: &[(&str, &str, &str)]) -> String {
        let mut t = format!(
            "#corpus\ttoy\n#title\tToy\n#source\thttps://example.org/toy\n\
             #licence\t{licence}\n#category\t{category}\n#credit\tToy, CC0\n\
             #speakers\tyes\n{COLUMNS}\n"
        );
        for (path, singer, split) in rows {
            t += &format!("{path}\t{ZEROS}\t0\t-\t{singer}\t{split}\t\n");
        }
        t
    }

    #[test]
    fn parses_and_refuses() {
        let m = Manifest::parse(&text("permissive", "CC0", &[("a/x.wav", "s1", "train")])).unwrap();
        assert_eq!(m.corpus, "toy");
        assert!(m.speakers);
        assert_eq!(m.rows[0].singer.as_deref(), Some("s1"));
        assert_eq!(m.rows[0].split, Split::Train);
        for bad in ["../x.wav", "/x.wav", "a//x.wav", "a/./x.wav", "c:x.wav"] {
            assert!(
                Manifest::parse(&text("permissive", "CC0", &[(bad, "-", "-")])).is_err(),
                "{bad}"
            );
        }
        let twice = text(
            "permissive",
            "CC0",
            &[("x.wav", "-", "-"), ("x.wav", "-", "-")],
        );
        assert!(Manifest::parse(&twice).is_err());
        let one = [("x.wav", "-", "-")];
        assert!(Manifest::parse(&text("permissive", "CC0", &one)).is_ok());
        assert!(Manifest::parse(&text("permissive", "CC0", &[])).is_err());
        assert!(Manifest::parse(&text("permissive", "CC BY-NC 4.0", &one)).is_err());
        assert!(
            Manifest::parse(&format!(
                "#colour\tred\n{}",
                text("permissive", "CC0", &one)
            ))
            .is_err()
        );
        for singer in ["s1", "-"] {
            let no_speakers = text("permissive", "CC0", &[("x.wav", singer, "-")])
                .replace("#speakers\tyes\n", "");
            assert!(Manifest::parse(&no_speakers).is_err(), "{singer}");
        }
        let extra = [("a.wav", "s1", "train"), ("b.wav", "s2", "-")];
        let err = Manifest::parse(&text("permissive", "CC0", &extra)).unwrap_err();
        assert!(err.to_string().contains("b.wav"), "{err}");
        let instruments =
            text("permissive", "CC0", &extra).replace("#speakers\tyes", "#speakers\tno");
        assert!(Manifest::parse(&instruments).is_ok());
        let unsplit = [("a.wav", "s1", "-"), ("b.wav", "-", "-")];
        assert!(Manifest::parse(&text("permissive", "CC0", &unsplit)).is_ok());
        let score = [("a.wav", "s1", "train"), ("b.wav", "-", "-")];
        assert!(Manifest::parse(&text("permissive", "CC0", &score)).is_ok());
        let toy = text("permissive", "CC0", &one);
        for bad in ["#corpus\t..", "#corpus\t.", "#source\tCC0"] {
            let key = &bad[..bad.find('\t').unwrap()];
            let line = toy.lines().find(|l| l.starts_with(key)).unwrap();
            assert!(Manifest::parse(&toy.replace(line, bad)).is_err(), "{bad}");
        }
        assert!(Manifest::parse(&text("permissive", "CC0", &[("x.wav", "", "-")])).is_err());
        let inside = text(
            "permissive",
            "CC0",
            &[("a", "-", "-"), ("a/x.wav", "-", "-")],
        );
        assert!(Manifest::parse(&inside).is_err());
        for bad in [
            "#source\thttps://",
            "#source\thttps:///toy",
            "#source\thttps://example.org/t\u{7}y",
            "#title\tToy\tmore",
        ] {
            let key = &bad[..bad.find('\t').unwrap()];
            let line = toy.lines().find(|l| l.starts_with(key)).unwrap();
            assert!(Manifest::parse(&toy.replace(line, bad)).is_err(), "{bad:?}");
        }
        let archive = format!(
            "#archive\thttps://example.org/toy.zip\n#archive_sha256\t{ZEROS}\n#archive_bytes\t10\n"
        );
        let md5 = "#archive_md5\t0123456789abcdef0123456789abcdef\n";
        let parsed = Manifest::parse(&format!("{archive}{md5}{toy}")).unwrap();
        assert_eq!(parsed.archive.unwrap().bytes, 10);
        for bad in [
            md5.to_string(),
            "#archive_bytes\t10\n".to_string(),
            archive.replace("#archive_bytes\t10\n", ""),
            archive.replace("#archive_bytes\t10", "#archive_bytes\tten"),
            format!("{archive}#archive_md5\t0123\n"),
            "#licence_url\thttp://example.org/licence\n".to_string(),
        ] {
            assert!(Manifest::parse(&format!("{bad}{toy}")).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn loads_a_file_named_as_its_corpus() {
        let dir = crate::cache::tests::scratch("load");
        let toy = text("permissive", "CC0", &[("x.wav", "-", "-")]);
        std::fs::write(dir.join("toy.tsv"), &toy).unwrap();
        std::fs::write(dir.join("other.tsv"), &toy).unwrap();
        assert_eq!(Manifest::load(&dir.join("toy.tsv")).unwrap().corpus, "toy");
        let err = Manifest::load(&dir.join("other.tsv")).unwrap_err();
        assert!(err.to_string().contains("not named as its file"), "{err}");
        assert!(Manifest::load(&dir.join("gone.tsv")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
