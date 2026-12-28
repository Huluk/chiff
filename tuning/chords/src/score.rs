//! How often the chords and the key found are those written.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use chiff::Micros;
use chiff::arrange::tuning::{Tables, track_chords_by, track_key_by};
use chiff::arrange::{Chord, ChordKind, Key};
use chiff_tune::{Error, Result};

use crate::fit::{KINDS, Prior, all, fit};
use crate::songs::Song;

/// Counts over bars, or halves of them, with a clear chord in which something is
/// sung.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Score {
    pub songs: usize,
    pub places: usize,
    /// Where the triad found is that written, in the key given and in that
    /// guessed; where its root is.
    pub chords: usize,
    pub roots: usize,
    pub guessed: usize,
    /// Songs whose key is guessed.
    pub keys: usize,
    /// The time sung, and that on a note of the triad found and of that written.
    pub sung: i64,
    pub held: i64,
    pub written: i64,
}

impl Score {
    pub fn add(&mut self, other: &Score) {
        self.songs += other.songs;
        self.places += other.places;
        self.chords += other.chords;
        self.roots += other.roots;
        self.guessed += other.guessed;
        self.keys += other.keys;
        self.sung += other.sung;
        self.held += other.held;
        self.written += other.written;
    }

    pub fn share(&self) -> f64 {
        100.0 * self.chords as f64 / self.places.max(1) as f64
    }
}

impl fmt::Display for Score {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let of_places = |n: usize| 100.0 * n as f64 / self.places.max(1) as f64;
        let of_time = |n: i64| 100.0 * n as f64 / self.sung.max(1) as f64;
        write!(
            f,
            "chord {:.1} %, root {:.1} %, chord in the key guessed {:.1} % of {}; \
             key {} of {}; sung on a note of the chord {:.1} % (written {:.1} %)",
            self.share(),
            of_places(self.roots),
            of_places(self.guessed),
            self.places,
            self.keys,
            self.songs,
            of_time(self.held),
            of_time(self.written),
        )
    }
}

fn triad(chord: Chord) -> usize {
    let kind = match chord.kind {
        ChordKind::Minor | ChordKind::MinorSeventh | ChordKind::MinorSixth => 1,
        ChordKind::Diminished | ChordKind::HalfDiminished => 2,
        _ => 0,
    };
    usize::from(chord.root) * 3 + kind
}

fn holds(triad: usize, key: u8) -> bool {
    let steps = [[0, 4, 7], [0, 3, 7], [0, 3, 6]][triad % 3];
    steps
        .iter()
        .any(|step| (triad / 3 + step) % 12 == usize::from(key % 12))
}

/// The triad that lasts longest from `start` to `end`, the first of equals.
fn longest(chords: &[(Micros, Chord)], start: i64, end: i64) -> Option<usize> {
    let mut lasting: Vec<(usize, i64)> = Vec::new();
    for (i, (from, chord)) in chords.iter().enumerate() {
        let to = chords.get(i + 1).map_or(end, |next| next.0.0);
        let lasts = to.min(end) - from.0.max(start);
        if lasts > 0 {
            match lasting.iter_mut().find(|l| l.0 == triad(*chord)) {
                Some(l) => l.1 += lasts,
                None => lasting.push((triad(*chord), lasts)),
            }
        }
    }
    let most = lasting.iter().map(|l| l.1).max()?;
    lasting.iter().find(|l| l.1 == most).map(|l| l.0)
}

pub fn score(tables: &Tables, song: &Song) -> Result<Score> {
    let refused = |e| Error::new(format!("a song of {}: {e}", song.composer));
    let find = |key: Key| track_chords_by(tables, &song.track, &song.bars, key).map_err(refused);
    let key = track_key_by(tables, &song.track, &song.bars)
        .map_err(refused)?
        .ok_or_else(|| Error::new(format!("a song of {} without notes", song.composer)))?;
    let (given, guessed) = (find(song.key)?, find(key)?);
    let mut score = Score {
        songs: 1,
        keys: usize::from(key == song.key),
        ..Score::default()
    };
    for (i, written) in song.written.iter().enumerate() {
        let Some(written) = *written else { continue };
        let (start, end) = song.frame(i);
        let found = longest(&given, start, end);
        let mut sung = 0;
        for event in &song.track.events {
            let chiff::Event::Note(note) = event else {
                continue;
            };
            let chiff::Pitch::Key(key) = note.pitch else {
                continue;
            };
            let time = (note.start.0 + note.length.0).min(end) - note.start.0.max(start);
            if time > 0 {
                sung += time;
                score.held += if found.is_some_and(|c| holds(c, key)) {
                    time
                } else {
                    0
                };
                score.written += if holds(written, key) { time } else { 0 };
            }
        }
        if sung == 0 {
            continue;
        }
        score.sung += sung;
        score.places += 1;
        score.chords += usize::from(found == Some(written));
        score.roots += usize::from(found.is_some_and(|found| found / 3 == written / 3));
        score.guessed += usize::from(longest(&guessed, start, end) == Some(written));
    }
    Ok(score)
}

pub fn score_all(tables: &Tables, songs: &[&Song]) -> Result<Score> {
    let mut sum = Score::default();
    for one in all(songs, |song| score(tables, song)) {
        sum.add(&one?);
    }
    Ok(sum)
}

/// The scores of the songs of each kind.
pub fn by_kind(tables: &Tables, songs: &[&Song]) -> Result<Vec<Score>> {
    let of = |kind: &&str| {
        let songs: Vec<&Song> = songs.iter().copied().filter(|s| s.kind == *kind).collect();
        score_all(tables, &songs)
    };
    KINDS.iter().map(of).collect()
}

/// Each song by tables fitted without its composer, by kind: the composers in
/// `folds` groups of about as many bars.
pub fn crossed(songs: &[Song], folds: usize, prior: &Prior) -> Result<Vec<Score>> {
    let mut sizes: BTreeMap<&str, usize> = BTreeMap::new();
    for song in songs {
        *sizes.entry(&song.composer).or_default() += song.places.len();
    }
    let mut order: Vec<(&str, usize)> = sizes.into_iter().collect();
    order.sort_by_key(|&(name, size)| (std::cmp::Reverse(size), name));
    let mut groups = vec![(0, BTreeSet::new()); folds];
    for (name, size) in order {
        if let Some(group) = groups.iter_mut().min_by_key(|group| group.0) {
            group.0 += size;
            group.1.insert(name);
        }
    }
    let mut sums = vec![Score::default(); KINDS.len()];
    for (_, out) in &groups {
        let is_out = |song: &&Song| out.contains(song.composer.as_str());
        let rest: Vec<&Song> = songs.iter().filter(|s| s.counted && !is_out(s)).collect();
        let tables = fit(&rest, prior);
        let out: Vec<&Song> = songs.iter().filter(is_out).collect();
        for (sum, score) in sums.iter_mut().zip(by_kind(&tables, &out)?) {
            sum.add(&score);
        }
    }
    Ok(sums)
}
