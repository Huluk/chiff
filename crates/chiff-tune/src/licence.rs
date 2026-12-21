//! Licence categories and what each may feed.

use crate::{Result, fail};
use std::fmt;

/// What a corpus's licence allows its measurements to feed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    /// CC0, public domain, MIT, BSD-2-Clause, BSD-3-Clause, Apache-2.0,
    /// ISC, zlib, CC BY 3.0 (also its country versions) and 4.0, ODC-By:
    /// any target, credited.
    Permissive,
    /// CC BY-SA 3.0 (also its country versions) and 4.0: only a target
    /// under CC BY-SA ([`Target::ShareAlikeData`]).
    ShareAlike,
    /// Terms the owner accepted for any target, credited.
    OwnerAccepted(Decision),
    /// CC BY-NC and CC BY-NC-SA 3.0 (also their country versions) and 4.0:
    /// reports only; never a fit or a written constant.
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
    /// as `YYYY-MM-DD: terms`) and `non-commercial`. The first three need
    /// a licence the gate knows as such, by name or SPDX id (the list is in
    /// the crate's README); any other licence only as `owner-accepted`.
    /// Refused also where the licence forbids derivatives (ND), is
    /// copyleft (GPL, MPL, GFDL, ODbL, CeCILL, SSPL and the like) or has a
    /// Commons Clause.
    pub fn parse(category: &str, licence: &str, decision: Option<&str>) -> Result<Self> {
        let tokens = words(licence);
        let flat = tokens.concat();
        if flat.contains("commonsclause") {
            return fail(format!(
                "licence {licence:?} has a Commons Clause; not usable"
            ));
        }
        let has =
            |token: &str, glued: &str| tokens.iter().any(|t| t == token) || flat.contains(glued);
        if has("nd", "noderiv") || flat.contains("nonderiv") {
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
            "cecill",
            "sspl",
            "serversidepublic",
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
        let expected = match parsed {
            Category::Permissive => Some(Known::Permissive),
            Category::ShareAlike => Some(Known::ShareAlike),
            Category::NonCommercial => Some(Known::NonCommercial),
            Category::OwnerAccepted(_) => None,
        };
        match Known::of(licence) {
            known if known == expected => {}
            None => {
                return fail(format!(
                    "licence {licence:?} is none the gate knows ({}); other terms \
                     only as owner-accepted, with the owner's decision",
                    Known::NAMES
                ));
            }
            Some(known) => {
                return fail(format!(
                    "licence {licence:?} is {}, not {category}",
                    known.name()
                ));
            }
        }
        Ok(parsed)
    }
}

/// The licences the gate knows, by what they allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Known {
    Permissive,
    ShareAlike,
    NonCommercial,
}

impl Known {
    fn name(self) -> &'static str {
        match self {
            Known::Permissive => "permissive",
            Known::ShareAlike => "share-alike",
            Known::NonCommercial => "non-commercial",
        }
    }

    const NAMES: &str = "permissive: CC0, public domain, MIT, BSD-2-Clause, BSD-3-Clause, \
                         Apache-2.0, ISC, zlib, CC BY 3.0 and 4.0, ODC-By; share-alike: \
                         CC BY-SA 3.0 and 4.0; non-commercial: CC BY-NC and CC BY-NC-SA \
                         3.0 and 4.0; CC 3.0 also in its country versions, as 3.0 DE \
                         or IGO";

    /// What `licence`, by its name or SPDX id, allows; `None` for one
    /// the gate does not know. Where a licence has versions, only those
    /// named in [`Known::NAMES`] are known.
    fn of(licence: &str) -> Option<Self> {
        const FILLERS: &[&str] = &[
            "the",
            "commons",
            "license",
            "licence",
            "version",
            "v",
            "clause",
            "international",
            "universal",
            "unported",
        ];
        let mut kept: Vec<String> = Vec::new();
        let spelled = words(licence).join(" ").replace("creative commons", "cc");
        for word in spelled.split(' ').filter(|w| !FILLERS.contains(w)) {
            let after_number = kept
                .last()
                .is_some_and(|w| w.bytes().all(|b| b.is_ascii_digit()));
            if !(word == "0" && after_number) {
                kept.push(word.to_string());
            }
        }
        let name = kept
            .join(" ")
            .replace("attribution", "by")
            .replace("share alike", "sa")
            .replace("sharealike", "sa")
            .replace("non commercial", "nc")
            .replace("noncommercial", "nc");
        let name = match name.strip_prefix("by ") {
            Some(rest) => format!("cc by {rest}"),
            None => name,
        };
        match without_port(&name) {
            "cc 0"
            | "cc 0 1"
            | "cc zero"
            | "cc zero 1"
            | "public domain"
            | "public domain mark"
            | "public domain mark 1"
            | "mit"
            | "bsd 2"
            | "bsd 2 simplified"
            | "bsd 3"
            | "bsd 3 new or revised"
            | "apache 2"
            | "isc"
            | "zlib"
            | "cc by 3"
            | "cc by 4"
            | "odc by"
            | "odc by 1"
            | "open data by"
            | "open data by 1" => Some(Known::Permissive),
            "cc by sa 3" | "cc by sa 4" => Some(Known::ShareAlike),
            "cc by nc 3" | "cc by nc 4" | "cc by nc sa 3" | "cc by nc sa 4" => {
                Some(Known::NonCommercial)
            }
            _ => None,
        }
    }
}

/// The jurisdictions of the CC 3.0 country versions, by code and English
/// name.
const PORTS: &[(&str, &str)] = &[
    ("am", "armenia"),
    ("at", "austria"),
    ("au", "australia"),
    ("az", "azerbaijan"),
    ("br", "brazil"),
    ("ca", "canada"),
    ("ch", "switzerland"),
    ("cl", "chile"),
    ("cn", "china mainland"),
    ("cr", "costa rica"),
    ("cz", "czech republic"),
    ("de", "germany"),
    ("ec", "ecuador"),
    ("ee", "estonia"),
    ("eg", "egypt"),
    ("es", "spain"),
    ("fr", "france"),
    ("ge", "georgia"),
    ("gr", "greece"),
    ("gt", "guatemala"),
    ("hk", "hong kong"),
    ("hr", "croatia"),
    ("ie", "ireland"),
    ("igo", "igo"),
    ("it", "italy"),
    ("lu", "luxembourg"),
    ("nl", "netherlands"),
    ("no", "norway"),
    ("nz", "new zealand"),
    ("ph", "philippines"),
    ("pl", "poland"),
    ("pr", "puerto rico"),
    ("pt", "portugal"),
    ("ro", "romania"),
    ("rs", "serbia"),
    ("sg", "singapore"),
    ("th", "thailand"),
    ("tw", "taiwan"),
    ("ug", "uganda"),
    ("us", "united states"),
    ("ve", "venezuela"),
    ("vn", "vietnam"),
    ("za", "south africa"),
];

/// A normalised CC 3.0 licence name without its jurisdiction
/// (`cc by 3 de` is `cc by 3`); any other name as it is.
fn without_port(name: &str) -> &str {
    match name.split_once(" 3 ") {
        Some((licence, place))
            if licence.starts_with("cc by")
                && PORTS
                    .iter()
                    .any(|&(code, country)| place == code || place == country) =>
        {
            &name[..licence.len() + " 3".len()]
        }
        _ => name,
    }
}

/// The words of a licence's text, lowercase, with letters and digits
/// apart (`ND4.0` is `nd`, `4`, `0`) and without the suffixes of
/// ordinals (`2nd` is `2`).
fn words(licence: &str) -> Vec<String> {
    let mut words = Vec::new();
    for part in licence.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut runs: Vec<String> = Vec::new();
        for c in part.chars() {
            let digit = c.is_ascii_digit();
            match runs.last_mut() {
                Some(run) if run.ends_with(|l: char| l.is_ascii_digit() == digit) => {
                    run.push(c.to_ascii_lowercase());
                }
                _ => runs.push(c.to_ascii_lowercase().to_string()),
            }
        }
        for (i, run) in runs.iter().enumerate() {
            let ordinal = i > 0 && *run == ordinal_suffix(&runs[i - 1]);
            if !ordinal {
                words.push(run.clone());
            }
        }
    }
    words
}

/// The English ordinal suffix of `number`'s digits (`th` for 11 to 13).
fn ordinal_suffix(number: &str) -> &'static str {
    let digits = number.as_bytes();
    let tens = digits.len() > 1 && digits[digits.len() - 2] == b'1';
    match digits.last() {
        Some(b'1') if !tens => "st",
        Some(b'2') if !tens => "nd",
        Some(b'3') if !tens => "rd",
        Some(d) if d.is_ascii_digit() => "th",
        _ => "",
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
            "MPL-2.0",
            "GNU General Public License v3",
            "Non-Commercial",
            "Creative Commons Attribution-NonCommercial 4.0",
            "Share-Alike",
            "Attribution-ShareAlike 4.0",
            "ODbL",
            "NoDerivs",
            "Attribution-NoDerivatives 4.0",
            "Apache-1.1",
            "BSD-4-Clause",
            "CC BY 2.0",
            "Attribution",
            "MIT-NC",
            "Apache-2.0 WITH LLVM-exception",
            "BSD-style but non-commercial",
            "MIT License, Commons Clause",
            "CC BY 2.0 DE",
            "CC-BY-2.5-CH",
            "CC BY 3.0 US with additional terms",
            "CC BY 3.0 DE + Commons Clause",
            "CC BY-NC 3.0 DE",
            "CC BY-ND 3.0 US",
            "MIT US",
            "CC BY 3.0 UK",
            "CC BY 3.0 JP",
        ] {
            assert!(
                Category::parse("permissive", licence, None).is_err(),
                "{licence}"
            );
        }
        assert!(Category::parse("non-commercial", "GPL-3.0", None).is_err());
        for licence in [
            "CC0 1.0 Universal",
            "The MIT License",
            "BSD-2-Clause",
            "Apache License, Version 2.0",
            "Creative Commons Attribution 4.0 International",
            "Attribution 4.0 International",
            "CC-BY-3.0",
            "ODC-By-1.0",
            "CC BY 3.0 US",
            "CC-BY-3.0-DE",
            "CC BY 3.0 IGO",
            "Creative Commons Attribution 3.0 Germany License",
            "Attribution 3.0 United States",
        ] {
            assert_eq!(
                Category::parse("permissive", licence, None),
                Ok(Category::Permissive),
                "{licence}"
            );
        }
        for (category, licence) in [
            ("permissive", "CeCILL-2.1"),
            ("permissive", "SSPL-1.0"),
            ("permissive", "free for research"),
            ("share-alike", "free for research"),
            ("non-commercial", "free for research"),
            ("share-alike", "CC BY 4.0"),
            ("non-commercial", "CC BY 4.0"),
            ("permissive", "CC BY-NC-ND 4.0"),
            ("non-commercial", "CC BY-NC-ND 4.0"),
        ] {
            assert!(
                Category::parse(category, licence, None).is_err(),
                "{category} {licence}"
            );
        }
        for licence in [
            "CeCILL-2.1",
            "SSPL-1.0",
            "CC BY-SA 4.0",
            "CC-BY-ND4.0",
            "CC BY-NC4.0",
            "Non-Derivative",
            "NonDerivs",
        ] {
            assert!(
                Category::parse("owner-accepted", licence, Some("2026-12-12: ok")).is_err(),
                "{licence}"
            );
        }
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
        assert!(
            Category::parse(
                "owner-accepted",
                "terms of the 2nd release",
                Some("2026-12-12: ok")
            )
            .is_ok()
        );
        for licence in ["CC BY-SA 3.0", "CC-BY-SA-3.0-AT"] {
            assert_eq!(
                Category::parse("share-alike", licence, None),
                Ok(Category::ShareAlike),
                "{licence}"
            );
        }
        assert!(Category::parse("share-alike", "CC BY-SA 2.0 DE", None).is_err());
        assert_eq!(
            Category::parse(
                "non-commercial",
                "Attribution-NonCommercial-ShareAlike 3.0 Unported",
                None
            ),
            Ok(Category::NonCommercial)
        );
        assert_eq!(
            Category::parse("non-commercial", "CC BY-NC 3.0 Netherlands", None),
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
