//! What a file's name tells of who sings what, per corpus, as
//! Tontreffer's `extract.dart` read it.

use chiff_tune::Result;
use chiff_tune::manifest::Row;
use serde::{Deserialize, Serialize};

/// A sung file's labels beside its singer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Labels {
    /// The choir's part, `S`, `A`, `T` or `B`.
    pub part: Option<char>,
    /// The vowel sung throughout, where the name gives one.
    pub vowel: Option<char>,
    /// The take: VocalSet's technique (`scales/vibrato`), a choir's piece.
    pub take: String,
}

/// The labels of `row` of `corpus`; `None` for a file without a singer
/// (a score, a pitch track, a mix); an error for a name not read as
/// expected, or one that names another singer than the manifest.
pub fn of(corpus: &str, row: &Row) -> Result<Option<Labels>> {
    let Some(listed) = row.singer.as_deref() else {
        return Ok(None);
    };
    let name = row.path.rsplit('/').next().unwrap_or_default();
    let labels = match corpus {
        "vocalset" => vocalset(&row.path, name),
        "csd" => csd(name),
        "cantoria" => cantoria(&row.path),
        _ => return Err(chiff_tune::Error::new(format!("no labels for {corpus}"))),
    };
    let fail = |why: String| {
        Err(chiff_tune::Error::new(format!(
            "{corpus}/{}: {why}",
            row.path
        )))
    };
    match labels {
        None => fail("a name not read".to_string()),
        Some((_, singer)) if singer != listed => fail(format!(
            "singer {listed} in the manifest, {singer} by the name"
        )),
        Some((labels, _)) => Ok(Some(labels)),
    }
}

/// `<singer>/<technique>/<variant>/<name>_<vowel>.wav`.
fn vocalset(path: &str, name: &str) -> Option<(Labels, String)> {
    let [singer, technique, variant, _] = path.split('/').collect::<Vec<_>>()[..] else {
        return None;
    };
    let stem = name.strip_suffix(".wav")?;
    let vowel = match stem.as_bytes() {
        [.., b'_', v @ (b'a' | b'e' | b'i' | b'o' | b'u')] => Some(char::from(*v)),
        _ => None,
    };
    let labels = Labels {
        part: None,
        vowel,
        take: format!("{technique}/{variant}"),
    };
    Some((labels, singer.to_string()))
}

/// `<piece>[_-]<part>[_]<number>…` (`rossinyol_Tenor1-09.wav`); the
/// singer is the part and number (`T1`).
fn csd(name: &str) -> Option<(Labels, String)> {
    name.strip_suffix(".wav")?;
    let piece_end = name.find(|c: char| !c.is_ascii_lowercase())?;
    let (piece, rest) = name.split_at(piece_end);
    let rest = rest
        .strip_prefix(['_', '-'])
        .filter(|_| !piece.is_empty())?;
    let (part, rest) = [
        ("Soprano", 'S'),
        ("ContraAlt", 'A'),
        ("tenor", 'T'),
        ("Tenor", 'T'),
        ("Bajos", 'B'),
        ("bajos", 'B'),
    ]
    .iter()
    .find_map(|(word, part)| rest.strip_prefix(word).map(|r| (*part, r)))?;
    let rest = rest.strip_prefix('_').unwrap_or(rest);
    let number = rest.chars().next().filter(char::is_ascii_digit)?;
    let labels = Labels {
        part: Some(part),
        vowel: None,
        take: piece.to_string(),
    };
    Some((labels, format!("{part}{number}")))
}

/// `Audio/Cantoria_<piece>_<part>.wav`; the singer is the part.
fn cantoria(path: &str) -> Option<(Labels, String)> {
    let stem = path.strip_prefix("Audio/")?.strip_suffix(".wav")?;
    let (piece, part) = stem.strip_prefix("Cantoria_")?.rsplit_once('_')?;
    let part = match part {
        "S" | "A" | "T" | "B" => part.chars().next()?,
        _ => return None,
    };
    let plain = !piece.is_empty()
        && piece
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    if !plain {
        return None;
    }
    let labels = Labels {
        part: Some(part),
        vowel: None,
        take: piece.to_string(),
    };
    Some((labels, part.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiff_tune::manifest::Split;

    fn row(path: &str, singer: &str) -> Row {
        Row {
            path: path.to_string(),
            sha256: String::new(),
            bytes: 0,
            url: None,
            singer: (singer != "-").then(|| singer.to_string()),
            split: Split::None,
            note: String::new(),
        }
    }

    fn labels(part: Option<char>, vowel: Option<char>, take: &str) -> Option<Labels> {
        Some(Labels {
            part,
            vowel,
            take: take.to_string(),
        })
    }

    #[test]
    fn reads_the_names_of_each_corpus() {
        let cases = [
            (
                "vocalset",
                "male9/scales/straight/m9_scales_straight_i.wav",
                "male9",
                labels(None, Some('i'), "scales/straight"),
            ),
            (
                "vocalset",
                "female9/excerpts/vibrato/f9_caro_vibrato.wav",
                "female9",
                labels(None, None, "excerpts/vibrato"),
            ),
            (
                "csd",
                "El Rossinyol/Individual voices/rossinyol_Tenor1-09.wav",
                "T1",
                labels(Some('T'), None, "rossinyol"),
            ),
            (
                "csd",
                "Locus Iste/Individual voices/locus_Bajos_1-02.wav",
                "B1",
                labels(Some('B'), None, "locus"),
            ),
            (
                "csd",
                "Nino Dios/Individual voices/nino_ContraAlt_307.wav",
                "A3",
                labels(Some('A'), None, "nino"),
            ),
            ("csd", "Nino Dios/midi/nino-alto-midi.mid", "-", None),
            (
                "cantoria",
                "Audio/Cantoria_EJB1_S.wav",
                "S",
                labels(Some('S'), None, "EJB1"),
            ),
        ];
        for (corpus, path, singer, want) in cases {
            assert_eq!(of(corpus, &row(path, singer)).unwrap(), want, "{path}");
        }
        for (corpus, path, singer) in [
            (
                "csd",
                "Locus Iste/Individual voices/locus_Bajos_1-02.wav",
                "B2",
            ),
            ("csd", "x/locus_Alto_1.wav", "A1"),
            ("cantoria", "Audio/Cantoria_EJB1_Mix.wav", "S"),
            ("vocalset", "male9/m9_i.wav", "male9"),
            ("kug-vqs", "a1_a_normal_S1.wav", "S1"),
        ] {
            assert!(of(corpus, &row(path, singer)).is_err(), "{path}");
        }
    }
}
