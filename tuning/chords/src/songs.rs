//! The songs: the voice and the chords of the piano, as read from the scores.

use std::path::Path;

use chiff::arrange::tuning::{Place, places, tune_of};
use chiff::arrange::{Bars, Key, Mode, Tune};
use chiff::{Event, Instrument, Micros, Piano, Pitch, Style, Track, TrackNote};
use chiff_tune::{Error, Result};

pub struct Song {
    pub composer: String,
    /// `lieder`, or what the list has under `set`: `folk`, `popular`, `hymn`.
    pub kind: String,
    /// Whether it has enough clear chords to be fitted to.
    pub counted: bool,
    /// Whether it is from PDMX.
    pub is_pdmx: bool,
    pub key: Key,
    pub track: Track,
    pub bars: Bars,
    /// The melody as chiff::arrange reads it from both.
    pub tune: Tune,
    /// The chord of each bar or half of one as 3 x root + kind (major, minor,
    /// diminished), where it is clear.
    pub written: Vec<Option<usize>>,
    /// Chords to a bar, one or two.
    pub each: usize,
    /// What chiff::arrange reads of it, and the chord written at each place, its
    /// root above the tonic.
    pub places: Vec<Place>,
    pub chords: Vec<Option<(usize, usize)>>,
}

impl Song {
    /// Where the bar or half with chord `i` starts and ends.
    pub fn frame(&self, i: usize) -> (i64, i64) {
        let (Micros(start), Micros(end)) = (
            self.bars.starts[i / self.each],
            self.bars.starts[i / self.each + 1],
        );
        let middle = start + (end - start) / 2;
        match (self.each, i % self.each) {
            (1, _) => (start, end),
            (_, 0) => (start, middle),
            _ => (middle, end),
        }
    }

    /// The sharps of its key signature, or its flats below 0.
    pub fn signature(&self) -> i8 {
        let above_major = match self.key.mode {
            Mode::Minor => 9,
            Mode::Dorian => 2,
            Mode::Mixolydian => 7,
            _ => 0,
        };
        let major = (self.key.tonic + 12 - above_major) % 12;
        // A fifth up for each sharp, from 5 flats to 6 sharps.
        (major as i8 * 7 + 5) % 12 - 5
    }

    pub fn is_minor(&self) -> bool {
        self.key.mode == Mode::Minor
    }

    /// Whether its mode has fitted tables of its own.
    pub fn is_fitted(&self) -> bool {
        matches!(self.key.mode, Mode::Major | Mode::Minor)
    }
}

/// The songs of `NAME.txt` and `NAME.tsv` in `dir`.
pub fn load(dir: &Path, name: &str) -> Result<Vec<Song>> {
    let read = |ending: &str| {
        let path = dir.join(format!("{name}.{ending}"));
        std::fs::read_to_string(&path).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    };
    let (songs, about) = (read("txt")?, read("tsv")?);
    let songs: Vec<&str> = songs.trim().split("\n\n").collect();
    let about: Vec<&str> = about.lines().skip(1).collect();
    if songs.len() != about.len() {
        return Err(Error::new(format!(
            "{name}: {} songs, {} named",
            songs.len(),
            about.len()
        )));
    }
    let is_sheet = name.starts_with("sheets");
    let numbered = songs.iter().zip(&about).enumerate();
    let song = |(i, (song, about)): (usize, (&&str, &&str))| {
        parse(song, about, is_sheet)
            .ok_or_else(|| Error::new(format!("{name}: song {} cannot be read", i + 1)))
    };
    numbered.map(song).collect()
}

fn parse(song: &str, about: &str, is_sheet: bool) -> Option<Song> {
    let mut lines = song.lines().map(|line| {
        let numbers = line.split_whitespace().map(|n| n.parse::<i64>().ok());
        numbers.collect::<Option<Vec<i64>>>()
    });
    let (head, starts, written) = (lines.next()??, lines.next()??, lines.next()??);
    let note = |line: Option<Vec<i64>>| {
        let line = line?;
        let (start, end, key) = (*line.first()?, *line.get(1)?, *line.get(2)?);
        let key = Pitch::Key(u8::try_from(key).ok()?);
        Some(Event::Note(TrackNote::new(
            key,
            Micros(start),
            Micros(end - start),
        )))
    };
    let notes: Vec<Event> = lines.map(note).collect::<Option<_>>()?;
    let about: Vec<&str> = about.split('\t').collect();
    let tonic = u8::try_from(*head.get(2)?).ok()?;
    let mode = match *about.get(3)? {
        "major" => Mode::Major,
        "minor" => Mode::Minor,
        "dorian" => Mode::Dorian,
        "mixolydian" => Mode::Mixolydian,
        _ => return None,
    };
    let bars = Bars::new(
        starts.into_iter().map(Micros).collect(),
        u8::try_from(head[0]).ok()?,
    );
    let bars = bars.division(u8::try_from(head[1]).ok()?);
    let track = Track::new(Instrument::Piano(Piano::default()), Style::Melody, notes);
    let tune = tune_of(&track, &bars).ok()?;
    let of_bar = 4 * tune.quarter * i64::from(tune.metre.beats) / i64::from(tune.metre.unit);
    let each = written.len() / (bars.starts.len() - 1);
    let written: Vec<Option<usize>> = written
        .into_iter()
        .map(|c| usize::try_from(c).ok())
        .collect();
    let places = places(&tune);
    let chord = |place: &Place| {
        let half = usize::from(each == 2 && place.start % of_bar * 2 >= of_bar);
        let chord = (*written.get((place.start / of_bar) as usize * each + half)?)?;
        Some(((chord / 3 + 12 - usize::from(tonic)) % 12, chord % 3))
    };
    // Of a tune by nobody in particular its own name.
    let (composer, kind) = if is_sheet {
        (*about.get(2)?, *about.get(1)?)
    } else {
        (*about.first()?, "lieder")
    };
    Some(Song {
        composer: composer.to_owned(),
        kind: kind.to_owned(),
        counted: *about.get(5)? == "yes",
        is_pdmx: about.get(6)?.starts_with("pdmx/"),
        key: Key::new(tonic, mode),
        chords: places.iter().map(chord).collect(),
        track,
        bars,
        written,
        each,
        places,
        tune,
    })
}
