//! A recipe's written-down choices: `tuning/<recipe>/inputs.toml`.
//!
//! Sections `limits` (the fit's bounds and priors), `adjust` (named steps
//! between fit and emit, by ear), `fixed` (fitted fields chosen by ear
//! instead), `tolerance` (for the check) and `data` (corpora, rows,
//! `legacy_check_singers`). Each entry is a table with `value`, who set it
//! (`by`), when (`date`, `YYYY-MM-DD`) and optionally `why`:
//!
//! ```toml
//! [tolerance.f1]
//! value = "3 %"
//! by = "owner"
//! date = "2026-12-21"
//! ```

use crate::{Result, fail, io_at};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One choice.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The value.
    pub value: toml::Value,
    /// Who set it.
    pub by: String,
    /// When, `YYYY-MM-DD`.
    pub date: String,
    /// Why, where not plain.
    pub why: Option<String>,
}

impl Entry {
    /// The value as a number.
    pub fn number(&self) -> Result<f64> {
        match self.value {
            toml::Value::Float(x) => Ok(x),
            toml::Value::Integer(x) => Ok(x as f64),
            _ => fail(format!("{:?} is not a number", self.value)),
        }
    }

    /// The value as a list of numbers.
    pub fn numbers(&self) -> Result<Vec<f64>> {
        numbers(&self.value)
    }

    /// The value as a list of names.
    pub fn names(&self) -> Result<Vec<String>> {
        let name = |v: &toml::Value| v.as_str().map(String::from);
        let names = self.value.as_array();
        let names = names.and_then(|all| all.iter().map(name).collect());
        names.ok_or_else(|| crate::Error::new(format!("{:?} is not a list of names", self.value)))
    }

    /// The value as a list of lists of numbers.
    pub fn rows(&self) -> Result<Vec<Vec<f64>>> {
        match self.value.as_array() {
            Some(rows) => rows.iter().map(numbers).collect(),
            None => fail(format!("{:?} is not a list of lists", self.value)),
        }
    }
}

fn numbers(value: &toml::Value) -> Result<Vec<f64>> {
    let number = |v: &toml::Value| v.as_float().or(v.as_integer().map(|n| n as f64));
    let numbers = value
        .as_array()
        .and_then(|a| a.iter().map(number).collect());
    numbers.ok_or_else(|| crate::Error::new(format!("{value:?} is not a list of numbers")))
}

/// How far a check's refit may lie from the shipped value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tolerance {
    /// In the field's unit (a number in the file).
    Absolute(f64),
    /// A share of the shipped value (`"3 %"` in the file).
    Relative(f64),
}

impl Tolerance {
    fn parse(entry: &Entry) -> Result<Self> {
        if let toml::Value::String(s) = &entry.value {
            let share = s
                .strip_suffix('%')
                .and_then(|n| n.trim().parse::<f64>().ok());
            return match share {
                Some(p) if p.is_finite() && p >= 0.0 => Ok(Tolerance::Relative(p / 100.0)),
                _ => fail(format!(
                    "tolerance {s:?} is not \"<n> %\", n finite and at least 0"
                )),
            };
        }
        match entry.number()? {
            x if x.is_finite() && x >= 0.0 => Ok(Tolerance::Absolute(x)),
            x => fail(format!("tolerance {x} is not finite and at least 0")),
        }
    }

    /// Whether `refit` lies within this of `shipped`.
    pub fn holds(self, shipped: f64, refit: f64) -> bool {
        let allowed = match self {
            Tolerance::Absolute(a) => a,
            Tolerance::Relative(r) => r * shipped.abs(),
        };
        (refit - shipped).abs() <= allowed
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    limits: BTreeMap<String, Entry>,
    #[serde(default)]
    adjust: BTreeMap<String, Entry>,
    #[serde(default)]
    fixed: BTreeMap<String, Entry>,
    #[serde(default)]
    tolerance: BTreeMap<String, Entry>,
    #[serde(default)]
    data: BTreeMap<String, Entry>,
}

/// A recipe's inputs.
#[derive(Debug, Default)]
pub struct Inputs {
    file: File,
    sha256: String,
}

impl Inputs {
    /// Reads and checks the file at `path`.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(io_at(path))?;
        Self::parse(&text).map_err(|e| crate::Error::new(format!("{}: {e}", path.display())))
    }

    /// Reads and checks an inputs file's text.
    pub fn parse(text: &str) -> Result<Self> {
        let file: File = toml::from_str(text).map_err(|e| crate::Error::new(e.to_string()))?;
        let sections = [
            &file.limits,
            &file.adjust,
            &file.fixed,
            &file.tolerance,
            &file.data,
        ];
        for (name, entry) in sections.iter().flat_map(|s| s.iter()) {
            if entry.by.trim().is_empty() || !is_date(&entry.date) {
                return fail(format!("{name}: needs by and date (YYYY-MM-DD)"));
            }
        }
        for entry in file.tolerance.values() {
            Tolerance::parse(entry)?;
        }
        let inputs = Inputs {
            file,
            sha256: crate::cache::sha256_bytes(text.as_bytes()),
        };
        inputs.legacy_check_singers()?;
        Ok(inputs)
    }

    /// The sha256 of the file's text.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    fn get<'a>(section: &'a BTreeMap<String, Entry>, kind: &str, name: &str) -> Result<&'a Entry> {
        section
            .get(name)
            .ok_or_else(|| crate::Error::new(format!("no {kind} {name:?} in the inputs")))
    }

    /// The limit `name`.
    pub fn limit(&self, name: &str) -> Result<&Entry> {
        Self::get(&self.file.limits, "limit", name)
    }

    /// The adjustment `name`.
    pub fn adjust(&self, name: &str) -> Result<&Entry> {
        Self::get(&self.file.adjust, "adjust", name)
    }

    /// All fixed values, by name.
    pub fn all_fixed(&self) -> &BTreeMap<String, Entry> {
        &self.file.fixed
    }

    /// The fixed value `name`.
    pub fn fixed(&self, name: &str) -> Result<&Entry> {
        Self::get(&self.file.fixed, "fixed", name)
    }

    /// The data entry `name`.
    pub fn data(&self, name: &str) -> Result<&Entry> {
        Self::get(&self.file.data, "data", name)
    }

    /// The tolerance of `field`: of the longest key that is the field or
    /// a `.`-separated start of it, else of `"*"`.
    pub fn tolerance(&self, field: &str) -> Result<Tolerance> {
        let matches = |key: &str| {
            key == "*"
                || key == field
                || field.strip_prefix(key).is_some_and(|r| r.starts_with('.'))
        };
        let best = self
            .file
            .tolerance
            .iter()
            .filter(|(k, _)| matches(k))
            .max_by_key(|(k, _)| if k.as_str() == "*" { 0 } else { k.len() });
        match best {
            Some((_, entry)) => Tolerance::parse(entry),
            None => fail(format!("no tolerance for {field:?} in the inputs")),
        }
    }

    /// The people (`corpus/singer`) whose validation rows the check
    /// may use (`[data.legacy_check_singers]`, a list); never a fit.
    pub fn legacy_check_singers(&self) -> Result<BTreeSet<String>> {
        let Some(entry) = self.file.data.get("legacy_check_singers") else {
            return Ok(BTreeSet::new());
        };
        let items = entry
            .value
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str()).collect::<Option<Vec<_>>>());
        match items {
            Some(Some(names))
                if names.iter().all(|n| {
                    n.split_once('/')
                        .is_some_and(|(corpus, singer)| !corpus.is_empty() && !singer.is_empty())
                }) =>
            {
                Ok(names.into_iter().map(String::from).collect())
            }
            _ => fail("legacy_check_singers: a list of \"corpus/singer\""),
        }
    }
}

/// Whether `text` is a day of the calendar as `YYYY-MM-DD`.
fn is_date(text: &str) -> bool {
    let b = text.as_bytes();
    let digits = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        });
    if !digits {
        return false;
    }
    let number = |at: std::ops::Range<usize>| text[at].parse::<u32>().unwrap_or(0);
    let (year, month, day) = (number(0..4), number(5..7), number(8..10));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (1..=days).contains(&day)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"
[tolerance."*"]
value = 0.5
by = "owner"
date = "2026-12-21"

[tolerance.men]
value = "3 %"
by = "owner"
date = "2026-12-21"

[tolerance."men.a.tilt"]
value = 0.25
by = "owner"
date = "2026-12-21"
why = "rounded by ear"

[data.legacy_check_singers]
value = ["vocalset/female2"]
by = "manager"
date = "2026-12-21"
"#;

    #[test]
    fn tolerances_by_the_longest_key() {
        let inputs = Inputs::parse(TEXT).unwrap();
        assert_eq!(
            inputs.tolerance("men.a.tilt"),
            Ok(Tolerance::Absolute(0.25))
        );
        assert_eq!(inputs.tolerance("men.a.f1"), Ok(Tolerance::Relative(0.03)));
        assert_eq!(inputs.tolerance("mental"), Ok(Tolerance::Absolute(0.5)));
        assert!(Tolerance::Relative(0.03).holds(-100.0, -103.0));
        assert!(!Tolerance::Relative(0.03).holds(100.0, 103.5));
        assert_eq!(inputs.legacy_check_singers().unwrap().len(), 1);
        let why = "by = \"owner\"\ndate = \"2026-12-21\"\nwhy";
        for bad in [
            "by = \"owner\"\ndate = \"2026-13-01\"\nwhy",
            "by = \"owner\"\ndate = \"2026-02-29\"\nwhy",
            "by = \" \"\ndate = \"2026-12-21\"\nwhy",
        ] {
            assert!(Inputs::parse(&TEXT.replace(why, bad)).is_err(), "{bad:?}");
        }
        let leap = "by = \"owner\"\ndate = \"2024-02-29\"\nwhy";
        assert!(Inputs::parse(&TEXT.replace(why, leap)).is_ok());
        for bad in ["\"3\"", "\"inf %\"", "inf", "nan"] {
            assert!(
                Inputs::parse(&TEXT.replace("\"3 %\"", bad)).is_err(),
                "{bad}"
            );
        }
        for bad in ["female2", "/", "/female2", "vocalset/"] {
            let list = format!("[\"{bad}\"]");
            assert!(
                Inputs::parse(&TEXT.replace("[\"vocalset/female2\"]", &list)).is_err(),
                "{bad}"
            );
        }
        assert!(Inputs::parse("[colour.x]\nvalue = 1\nby = \"a\"\ndate = \"2026-12-21\"").is_err());
    }

    #[test]
    fn reads_lists() {
        let entry = |value: &str| Entry {
            value: toml::from_str::<toml::Table>(&format!("v = {value}")).unwrap()["v"].clone(),
            by: "owner".to_string(),
            date: "2026-12-26".to_string(),
            why: None,
        };
        assert_eq!(entry("[1, 2.5]").numbers(), Ok(vec![1.0, 2.5]));
        assert_eq!(
            entry("[[1, 2.5], [3]]").rows(),
            Ok(vec![vec![1.0, 2.5], vec![3.0]])
        );
        assert!(entry("[1, \"2\"]").numbers().is_err());
        assert!(entry("[1, 2]").rows().is_err());
        assert!(entry("1").numbers().is_err());
    }

    #[test]
    fn loads_a_file() {
        let dir = crate::cache::tests::scratch("inputs");
        let path = dir.join("inputs.toml");
        std::fs::write(&path, TEXT).unwrap();
        let inputs = Inputs::load(&path).unwrap();
        assert_eq!(inputs.sha256(), crate::cache::sha256_bytes(TEXT.as_bytes()));
        let err = Inputs::load(&dir.join("gone.toml")).unwrap_err();
        assert!(err.to_string().contains("gone.toml"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
