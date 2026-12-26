//! Puts new tunes into the sheets to fit to and those to test by, each tune once.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use chiff_tune::{Error, Result};
use md5::{Digest, Md5};

/// Notes in a row that two versions of a tune share, counted by their places in
/// the scale, and how many such rows: at least `FEWEST`, `OF_SHORTER` of those of
/// the shorter tune and `OF_BOTH` of those of the two together. By ear and eye:
/// with 7 notes and no `OF_BOTH`, scales made one tune of 470.
const ROW: usize = 8;
const FEWEST: usize = 4;
const OF_SHORTER: f64 = 0.4;
const OF_BOTH: f64 = 0.15;

/// The fewest letters and digits of a title that tells a tune.
const TITLE: usize = 6;

/// One tune in so many of each kind is for the test.
const TEST: usize = 3;

const HEAD: &str = "composer\tset\tsong\tmode\tmetre\tcounted\tfile\n";

#[derive(Clone, Copy, PartialEq)]
enum From {
    Train,
    Test,
    New,
    LiederTrain,
    LiederTest,
    Apart,
}

struct Tune {
    from: From,
    columns: Vec<String>,
    text: String,
    /// Each `ROW` notes in a row.
    rows: BTreeSet<Vec<u8>>,
}

impl Tune {
    fn kind(&self) -> &str {
        &self.columns[1]
    }

    fn file(&self) -> &str {
        &self.columns[6]
    }

    fn is_counted(&self) -> bool {
        self.columns[5] == "yes"
    }

    /// Its place in the draw.
    fn lot(&self) -> [u8; 16] {
        let name = self.file().rsplit('/').next().unwrap_or_default();
        Md5::digest(name.as_bytes()).into()
    }
}

/// The notes counted from the tonic of the major key with the same signature.
fn rows(keys: &[u8], tonic: u8, mode: &str) -> BTreeSet<Vec<u8>> {
    let degree = match mode {
        "dorian" => 2,
        "mixolydian" => 7,
        "minor" => 9,
        _ => 0,
    };
    let classes: Vec<u8> = keys
        .iter()
        .map(|key| (key + 24 + degree - tonic) % 12)
        .collect();
    classes.windows(ROW).map(<[u8]>::to_vec).collect()
}

/// A title without its articles, what is in brackets and all but letters and
/// digits, unless too short to tell a tune.
fn title(song: &str) -> Option<String> {
    let mut depth = 0;
    let mut open = String::new();
    for c in song.to_lowercase().chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            c if depth == 0 => open.push(c),
            _ => {}
        }
    }
    let open = open.trim();
    let open = open.strip_prefix("the ").unwrap_or(open);
    let open = open.strip_suffix(", the").unwrap_or(open);
    let open = open.strip_suffix(", a").unwrap_or(open);
    let plain: String = open.chars().filter(|c| c.is_alphanumeric()).collect();
    (plain.chars().count() >= TITLE).then_some(plain)
}

/// The tunes of a list and its text file; none where there is no list and
/// `optional`.
fn load(list: &Path, from: From, optional: bool) -> Result<Vec<Tune>> {
    if optional && !list.exists() {
        return Ok(Vec::new());
    }
    let read = |path: &Path| {
        std::fs::read_to_string(path).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    };
    let (about, songs) = (read(list)?, read(&list.with_extension("txt"))?);
    let about: Vec<&str> = about.lines().skip(1).collect();
    let songs: Vec<&str> = songs
        .trim()
        .split("\n\n")
        .filter(|s| !s.is_empty())
        .collect();
    if songs.len() != about.len() {
        let why = format!(
            "{}: {} songs, {} named",
            list.display(),
            songs.len(),
            about.len()
        );
        return Err(Error::new(why));
    }
    let tune = |(line, song): (&&str, &&str)| {
        let columns: Vec<String> = line.split('\t').map(str::to_owned).collect();
        let number = |line: &str, i: usize| line.split(' ').nth(i)?.parse::<u8>().ok();
        let tonic = number(song.lines().next()?, 2)?;
        let keys: Option<Vec<u8>> = song.lines().skip(3).map(|note| number(note, 2)).collect();
        let rows = rows(&keys?, tonic, columns.get(3)?);
        let text = (*song).to_owned();
        (columns.len() == 7).then_some(Tune {
            from,
            columns,
            text,
            rows,
        })
    };
    let read = |pair: (&&str, &&str)| {
        tune(pair).ok_or_else(|| Error::new(format!("{}: cannot read {}", list.display(), pair.0)))
    };
    about.iter().zip(&songs).map(read).collect()
}

/// The melodies of `apart.tsv`: song, tonic, mode and the MIDI keys.
fn load_apart(path: &Path) -> Result<Vec<Tune>> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
    let tune = |line: &str| {
        let [song, tonic, mode, keys] = line.split('\t').collect::<Vec<_>>()[..] else {
            return None;
        };
        let keys: Option<Vec<u8>> = keys.split(' ').map(|key| key.parse().ok()).collect();
        Some(Tune {
            from: From::Apart,
            columns: ["-", "apart", song, mode, "", "", ""]
                .map(str::to_owned)
                .to_vec(),
            text: String::new(),
            rows: rows(&keys?, tonic.parse().ok()?, mode),
        })
    };
    let read = |line| {
        tune(line).ok_or_else(|| Error::new(format!("{}: cannot read {line}", path.display())))
    };
    text.lines().skip(1).map(read).collect()
}

/// The versions of each tune together, as places in `tunes`.
fn families(tunes: &[Tune]) -> Vec<Vec<usize>> {
    fn first(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i {
            of[i] = of[of[i]];
            i = of[i];
        }
        i
    }
    let mut of: Vec<usize> = (0..tunes.len()).collect();
    let mut join = |a: usize, b: usize| {
        let (a, b) = (first(&mut of, a), first(&mut of, b));
        of[a.max(b)] = a.min(b);
    };
    let mut with: BTreeMap<&[u8], Vec<usize>> = BTreeMap::new();
    let mut titles: BTreeMap<String, usize> = BTreeMap::new();
    for (i, tune) in tunes.iter().enumerate() {
        let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
        for row in &tune.rows {
            let others = with.entry(row).or_default();
            for &other in &*others {
                *shared.entry(other).or_default() += 1;
            }
            others.push(i);
        }
        for (other, shared) in shared {
            let (a, b) = (tune.rows.len(), tunes[other].rows.len());
            if shared >= FEWEST
                && shared as f64 >= OF_SHORTER * a.min(b) as f64
                && shared as f64 >= OF_BOTH * (a + b - shared) as f64
            {
                join(i, other);
            }
        }
        // Many a composer set the same words.
        if matches!(tune.from, From::Train | From::Test | From::New)
            && let Some(title) = title(&tune.columns[2])
        {
            join(i, *titles.entry(title).or_insert(i));
        }
    }
    let mut families: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..tunes.len() {
        families.entry(first(&mut of, i)).or_default().push(i);
    }
    families.into_values().collect()
}

/// Where each tune goes: those that have a place keep it; of the new ones, one
/// version of each tune not there yet, a third of each kind to the test. None that
/// is in the Lieder of one set goes to the other's sheets, and none that is kept
/// apart to either.
fn place(tunes: &[Tune]) -> [Vec<usize>; 2] {
    let having = |from| (0..tunes.len()).filter(move |&i| tunes[i].from == from);
    let mut train: Vec<usize> = having(From::Train).collect();
    let mut test: Vec<usize> = having(From::Test).collect();
    let mut drawn: BTreeMap<&str, Vec<(usize, bool, bool)>> = BTreeMap::new();
    for family in families(tunes) {
        let has = |from| family.iter().any(|&i| tunes[i].from == from);
        if has(From::Train) || has(From::Test) || has(From::Apart) {
            continue;
        }
        let mut new = family
            .iter()
            .copied()
            .filter(|&i| tunes[i].from == From::New);
        let Some(first) = new.next() else { continue };
        let counted = |i: &usize| tunes[*i].is_counted();
        let best = Some(first)
            .into_iter()
            .chain(new)
            .find(counted)
            .unwrap_or(first);
        let of_kind = drawn.entry(tunes[best].kind()).or_default();
        of_kind.push((best, has(From::LiederTrain), has(From::LiederTest)));
    }
    for (kind, mut new) in drawn {
        new.sort_by_key(|&(i, ..)| tunes[i].lot());
        let of_kind = |all: &[usize]| all.iter().filter(|&&i| tunes[i].kind() == kind).count();
        let tested = of_kind(&test);
        let mut wanted = ((of_kind(&train) + tested + new.len()) / TEST).saturating_sub(tested);
        for (i, in_train, in_test) in new {
            if wanted > 0 && !in_train && tunes[i].is_counted() {
                wanted -= 1;
                test.push(i);
            } else if !in_test {
                train.push(i);
            }
        }
    }
    [train, test]
}

/// Adds the tunes of `list` to the sheets in `dir`; without sheets it draws both
/// anew.
pub fn split(dir: &Path, list: &Path) -> Result<()> {
    let sheets = [dir.join("sheets-train.tsv"), dir.join("sheets-test.tsv")];
    let mut tunes = load(&sheets[0], From::Train, true)?;
    tunes.extend(load(&sheets[1], From::Test, true)?);
    tunes.extend(load(list, From::New, false)?);
    tunes.extend(load(&dir.join("train.tsv"), From::LiederTrain, false)?);
    tunes.extend(load(&dir.join("test.tsv"), From::LiederTest, false)?);
    tunes.extend(load_apart(&dir.join("apart.tsv"))?);
    let write = |path: &Path, text: String| {
        std::fs::write(path, text).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    };
    for (path, mut places) in sheets.iter().zip(place(&tunes)) {
        let new = places
            .iter()
            .filter(|&&i| tunes[i].from == From::New)
            .count();
        println!(
            "{}: {} tunes, {new} of them new",
            path.display(),
            places.len()
        );
        places.sort_by_key(|&i| (tunes[i].kind(), tunes[i].columns[2].to_lowercase()));
        let lines = places.iter().map(|&i| tunes[i].columns.join("\t") + "\n");
        write(path, HEAD.to_owned() + &lines.collect::<String>())?;
        let texts: Vec<String> = places
            .iter()
            .map(|&i| tunes[i].text.clone() + "\n")
            .collect();
        write(&path.with_extension("txt"), texts.join("\n"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUNE: [u8; 16] = [
        60, 62, 64, 65, 67, 65, 64, 62, 60, 67, 72, 71, 69, 67, 65, 64,
    ];

    fn tune(from: From, song: &str, file: &str, keys: &[u8], tonic: u8) -> Tune {
        let columns = ["-", "folk", song, "major", "4/4", "yes", file];
        Tune {
            from,
            columns: columns.map(str::to_owned).to_vec(),
            text: String::new(),
            rows: rows(keys, tonic, "major"),
        }
    }

    #[test]
    fn knows_a_tune_in_another_key_and_by_its_title() {
        let higher = TUNE.map(|key| key + 5);
        let other = [
            60, 60, 67, 67, 69, 69, 67, 65, 65, 64, 64, 62, 62, 60, 67, 67,
        ];
        let tunes = [
            tune(From::New, "One", "1", &TUNE, 0),
            tune(From::New, "Two", "2", &higher, 5),
            tune(From::New, "The Same Title (1)", "3", &other, 0),
            tune(From::New, "Same title", "4", &TUNE[..9], 3),
        ];
        assert_eq!(families(&tunes), [vec![0, 1], vec![2, 3]]);
    }

    #[test]
    fn keeps_what_has_a_place_and_what_is_apart() {
        let song = |i: u8| {
            let mut keys = TUNE;
            keys.iter_mut()
                .enumerate()
                .for_each(|(n, key)| *key += (i * n as u8) % 7);
            keys
        };
        let tunes = [
            tune(From::Train, "a", "a", &song(1), 0),
            tune(From::Test, "b", "b", &song(2), 0),
            tune(From::Apart, "c", "", &song(3), 0),
            tune(From::New, "d", "d", &song(1), 0),
            tune(From::New, "e", "e", &song(2), 0),
            tune(From::New, "f", "f", &song(3), 0),
            tune(From::New, "g", "g", &song(4), 0),
        ];
        assert_eq!(place(&tunes), [vec![0, 6], vec![1]]);
    }
}
