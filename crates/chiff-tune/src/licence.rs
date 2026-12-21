//! Licence categories and what each may feed.

use crate::{Result, fail};
use std::fmt;

/// What a corpus's licence allows its measurements to feed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    /// CC0, public domain, MIT, CC BY: any target, credited.
    Permissive,
    /// CC BY-SA: only a target under CC BY-SA ([`Target::ShareAlikeData`]).
    ShareAlike,
    /// Terms the owner accepted for any target, credited.
    OwnerAccepted(Decision),
    /// NC: reports only; never a fit or a written constant.
    NonCommercial,
}

/// The owner's decision behind an [`Category::OwnerAccepted`] corpus.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Decision {
    /// The day of the decision, `YYYY-MM-DD`.
    pub date: String,
    /// The terms, quoted in one line.
    pub terms: String,
}

impl Category {
    /// The category stated by a manifest: `category` is one of
    /// `permissive`, `share-alike`, `owner-accepted` (with `decision`
    /// as `YYYY-MM-DD: terms`) and `non-commercial`. Refused when it
    /// contradicts `licence` (NC or SA in its name, also spelled out), the
    /// licence forbids derivatives (ND) or is another copyleft (GPL, MPL,
    /// GFDL, ODbL and the like).
    pub fn parse(category: &str, licence: &str, decision: Option<&str>) -> Result<Self> {
        let tokens: Vec<String> = licence
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(str::to_ascii_lowercase)
            .collect();
        let flat = tokens.concat();
        let has =
            |token: &str, words: &str| tokens.iter().any(|t| t == token) || flat.contains(words);
        if has("nd", "noderiv") {
            return fail(format!(
                "licence {licence:?} forbids derivatives; not usable"
            ));
        }
        let copyleft = tokens.iter().any(|t| {
            t.contains("gpl")
                || ["mpl", "gfdl", "fdl", "eupl", "cddl", "epl", "osl", "odbl"]
                    .contains(&t.as_str())
        }) || [
            "generalpublic",
            "mozillapublic",
            "freedocumentation",
            "eclipsepublic",
            "europeanunionpublic",
            "opendatabaselicense",
            "copyleft",
        ]
        .iter()
        .any(|w| flat.contains(w));
        if copyleft {
            return fail(format!("licence {licence:?} is copyleft; not usable"));
        }
        let parsed = match (category, decision) {
            ("permissive", None) => Category::Permissive,
            ("share-alike", None) => Category::ShareAlike,
            ("non-commercial", None) => Category::NonCommercial,
            ("owner-accepted", Some(d)) => Category::OwnerAccepted(Decision::parse(d)?),
            ("owner-accepted", None) => {
                return fail("category owner-accepted needs a decision: `YYYY-MM-DD: terms`");
            }
            ("permissive" | "share-alike" | "non-commercial", Some(_)) => {
                return fail(format!(
                    "a decision belongs to owner-accepted only, not {category}"
                ));
            }
            _ => return fail(format!("unknown category {category:?}")),
        };
        if has("nc", "noncommercial") && parsed != Category::NonCommercial {
            return fail(format!(
                "licence {licence:?} is non-commercial, not {category}"
            ));
        }
        if has("sa", "sharealike")
            && matches!(parsed, Category::Permissive | Category::OwnerAccepted(_))
        {
            return fail(format!(
                "licence {licence:?} is share-alike, not {category}"
            ));
        }
        Ok(parsed)
    }
}

impl Decision {
    fn parse(text: &str) -> Result<Self> {
        let Some((date, terms)) = text.split_once(':') else {
            return fail(format!("decision {text:?} is not `YYYY-MM-DD: terms`"));
        };
        let terms = terms.trim();
        if !is_date(date) || terms.is_empty() || terms.chars().any(char::is_control) {
            return fail(format!("decision {text:?} is not `YYYY-MM-DD: terms`"));
        }
        Ok(Decision {
            date: date.to_string(),
            terms: terms.to_string(),
        })
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Category::Permissive => f.write_str("permissive"),
            Category::ShareAlike => f.write_str("share-alike"),
            Category::OwnerAccepted(d) => {
                write!(f, "owner-accepted ({}: {:?})", d.date, d.terms)
            }
            Category::NonCommercial => f.write_str("non-commercial"),
        }
    }
}

/// Whether `text` is a day of the calendar as `YYYY-MM-DD`.
pub(crate) fn is_date(text: &str) -> bool {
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

/// Where emitted values are written, by its licence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// `crates/chiff`, MIT; credits in `CREDITS.md`.
    Chiff,
    /// A data package under CC BY-SA 4.0 (`crates/chiff-organ`); credits in
    /// its `CREDITS.md`.
    ShareAlikeData,
}

impl Target {
    /// Whether values measured on data of `category` may be written here.
    pub fn admits(self, category: &Category) -> bool {
        match category {
            Category::Permissive | Category::OwnerAccepted(_) => true,
            Category::ShareAlike => self == Target::ShareAlikeData,
            Category::NonCommercial => false,
        }
    }

    /// The credits file, from the repository's root.
    pub fn credits(self) -> &'static str {
        match self {
            Target::Chiff => "CREDITS.md",
            Target::ShareAlikeData => "crates/chiff-organ/CREDITS.md",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_agrees_with_licence() {
        assert_eq!(
            Category::parse("permissive", "CC BY 4.0", None),
            Ok(Category::Permissive)
        );
        assert_eq!(
            Category::parse("share-alike", "CC-BY-SA-4.0", None),
            Ok(Category::ShareAlike)
        );
        let iowa = Category::parse(
            "owner-accepted",
            "free to use without restrictions",
            Some("2026-12-12: may be used for any projects, without restrictions"),
        )
        .unwrap();
        assert!(Target::Chiff.admits(&iowa));
        assert!(Category::parse("permissive", "CC BY-NC 4.0", None).is_err());
        assert!(Category::parse("share-alike", "CC BY-NC-SA 4.0", None).is_err());
        assert!(Category::parse("permissive", "CC BY-SA 4.0", None).is_err());
        assert!(Category::parse("permissive", "CC BY-ND 4.0", None).is_err());
        assert!(Category::parse("owner-accepted", "custom", None).is_err());
        assert!(Category::parse("owner-accepted", "custom", Some("yesterday: ok")).is_err());
        assert!(Category::parse("permissive", "CC0", Some("2026-12-12: x")).is_err());
        for licence in [
            "GPL-3.0",
            "LGPL-2.1-or-later",
            "AGPL-3.0",
            "MPL-2.0",
            "GFDL-1.3",
            "GNU General Public License v3",
            "Non-Commercial",
            "Creative Commons Attribution-NonCommercial 4.0",
            "Share-Alike",
            "Attribution-ShareAlike 4.0",
            "ODbL",
            "NoDerivs",
            "Attribution-NoDerivatives 4.0",
        ] {
            assert!(
                Category::parse("permissive", licence, None).is_err(),
                "{licence}"
            );
        }
        assert!(Category::parse("non-commercial", "GPL-3.0", None).is_err());
        for decision in [
            "0000-00-00: ok",
            "2026-99-99: ok",
            "2026-02-29: ok",
            "2026-12-12: one\ntwo",
        ] {
            assert!(
                Category::parse("owner-accepted", "custom", Some(decision)).is_err(),
                "{decision:?}"
            );
        }
        assert!(Category::parse("owner-accepted", "custom", Some("2024-02-29: ok")).is_ok());
        assert_eq!(
            Category::parse("share-alike", "Attribution-ShareAlike 4.0", None),
            Ok(Category::ShareAlike)
        );
        assert_eq!(
            Category::parse(
                "non-commercial",
                "Attribution-NonCommercial-ShareAlike",
                None
            ),
            Ok(Category::NonCommercial)
        );
    }

    #[test]
    fn targets_admit_by_licence() {
        let nc = Category::NonCommercial;
        let sa = Category::ShareAlike;
        assert!(!Target::Chiff.admits(&sa));
        assert!(Target::ShareAlikeData.admits(&sa));
        assert!(!Target::Chiff.admits(&nc));
        assert!(!Target::ShareAlikeData.admits(&nc));
    }
}
