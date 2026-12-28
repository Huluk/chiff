//! Tuning tables: the Hz of every key.

use core::f64::consts::LN_2;

use crate::error::Error;
use crate::math::note_of;
use crate::pitch::KeyTuning;

/// How keys get their Hz. Tracks of one session are tuned together.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Tuning {
    /// Every key where the table puts it, wherever and with whatever it
    /// sounds.
    Table(TuningTable),
}

/// The Hz of every key, from A4. Its representation is private, so that
/// it may change; read it through [`TuningTable::hz`] and
/// [`TuningTable::cents`].
#[derive(Debug, Clone, PartialEq)]
pub struct TuningTable {
    system: System,
}

#[derive(Debug, Clone, PartialEq)]
enum System {
    Equal,
    Twelve([f64; 12]),
    Scala(Scala),
}

/// A Scala scale and its keyboard map.
#[derive(Debug, Clone, PartialEq)]
struct Scala {
    /// The cents of degrees 1 to n; the last is the period.
    pitches: Vec<f64>,
    map: KeyMap,
}

/// Which degree each key plays and where the scale is anchored.
#[derive(Debug, Clone, PartialEq)]
enum KeyMap {
    /// Degree 0 on key 60: of a scale of 12 notes key 69 at A4, of any
    /// other key 60 at C4 in equal temperament from A4.
    Default,
    Kbm(Kbm),
}

#[derive(Debug, Clone, PartialEq)]
struct Kbm {
    first: u8,
    last: u8,
    middle: u8,
    /// The degree of the reference key and its Hz.
    reference: (i64, f64),
    octave_degree: i64,
    /// How many keys the pattern spans; 0: every key a degree.
    size: i64,
    /// One degree or none per place of the pattern, as far as the map
    /// gives them; those left out are none.
    mapping: Vec<Option<i64>>,
}

/// The highest MIDI key.
const MAX_KEY: u8 = 127;

impl TuningTable {
    /// Equal temperament.
    pub fn equal() -> TuningTable {
        TuningTable {
            system: System::Equal,
        }
    }

    /// Twelve offsets in cents from equal temperament, C to B, the same
    /// in every octave. Each must be finite, else
    /// [`Error::InvalidTuning`] at its place (1 for C) when a track is made
    /// or asked for a key.
    pub fn twelve(offsets: [f64; 12]) -> TuningTable {
        TuningTable {
            system: System::Twelve(offsets),
        }
    }

    /// A Scala scale (`.scl`) and keyboard map (`.kbm`), as text.
    /// Without a map, degree 0 sounds on key 60, and a scale of 12 notes is
    /// tuned so that key 69 is A4, any other so that key 60 is C4 in equal
    /// temperament from A4; with one, keys sound as it maps them, its
    /// reference key at its own Hz, whatever A4 is; its octave degree and
    /// its degrees whole numbers of 32 bits, unmapped keys `x` or `X`.
    /// Lines starting with `!` are comments. [`Error::InvalidTuning`]
    /// names the first line it cannot read.
    pub fn scala(scl: &str, kbm: Option<&str>) -> Result<TuningTable, Error> {
        let pitches = parse_scl(scl)?;
        let map = match kbm {
            None => KeyMap::Default,
            Some(kbm) => KeyMap::Kbm(parse_kbm(kbm, &pitches)?),
        };
        Ok(TuningTable {
            system: System::Scala(Scala { pitches, map }),
        })
    }

    /// The Hz of `key` with A4 at `a4_hz`: [`Error::InvalidA4`] for an A4
    /// outside 220 to 880 Hz; [`Error::InvalidTuning`] for an offset
    /// of [`TuningTable::twelve`] not finite; [`Error::InvalidKey`] for a
    /// key above 127, one the map leaves out, or one the table tunes to
    /// no finite Hz above 0.
    pub fn hz(&self, key: u8, a4_hz: f64) -> Result<f64, Error> {
        check_a4(a4_hz)?;
        if key > MAX_KEY {
            return Err(invalid_key(key));
        }
        let hz = match &self.system {
            System::Equal => key_hz(key, 0.0, a4_hz),
            System::Twelve(offsets) => {
                check_offsets(offsets)?;
                key_hz(key, offsets[usize::from(key % 12)], a4_hz)
            }
            System::Scala(scala) => scala.hz(key, a4_hz)?,
        };
        if !(hz.is_finite() && hz > 0.0) {
            return Err(invalid_key(key));
        }
        Ok(hz)
    }

    /// `key` as tuned here with A4 at `a4_hz`, in cents from equal
    /// temperament: of a table with a keyboard map, whose pitch is its
    /// own, against equal temperament from that A4. Its errors are those
    /// of [`TuningTable::hz`], and [`Error::InvalidKey`] where the cents
    /// are not finite.
    pub fn cents(&self, key: u8, a4_hz: f64) -> Result<f64, Error> {
        let hz = self.hz(key, a4_hz)?;
        let cents = match &self.system {
            System::Equal => 0.0,
            System::Twelve(offsets) => offsets[usize::from(key % 12)],
            System::Scala(_) => 1200.0 * (hz / key_hz(key, 0.0, a4_hz)).ln() / LN_2,
        };
        if !cents.is_finite() {
            return Err(invalid_key(key));
        }
        Ok(cents)
    }

    /// Where A4 is as tuned here with A4 at `a4_hz`: at key 69 where twelve
    /// keys are about an octave, else at `a4_hz`, as key 69 is no A then.
    pub(crate) fn a4(&self, a4_hz: f64) -> f64 {
        let hz = |key| self.hz(key, a4_hz).ok();
        let Some(tuned) = hz(69) else {
            return a4_hz;
        };
        let is_octave = |low: u8| match (hz(low), hz(low + 12)) {
            (Some(low), Some(high)) => (note_of(high) - note_of(low) - 12.0).abs() < 0.5,
            _ => false,
        };
        if (0..=MAX_KEY - 12).any(is_octave) {
            tuned
        } else {
            a4_hz
        }
    }

    /// Every key as tuned here with A4 at `a4_hz`.
    pub(crate) fn keys(&self, a4_hz: f64) -> Option<KeyTuning> {
        KeyTuning::of(|key| self.hz(key, a4_hz).ok())
    }

    /// Whether the table can tune: offsets finite.
    pub(crate) fn check(&self) -> Result<(), Error> {
        match &self.system {
            System::Twelve(offsets) => check_offsets(offsets),
            _ => Ok(()),
        }
    }
}

/// The Hz of `key`, `cents` off equal temperament from A4 at
/// `a4_hz`, as Tontreffer's `midiToHz(midi + cents / 100)`.
pub(crate) fn key_hz(key: u8, cents: f64, a4_hz: f64) -> f64 {
    let midi = f64::from(key) + cents / 100.0;
    a4_hz * 2f64.powf((midi - 69.0) / 12.0)
}

/// [`Error::InvalidA4`] for an A4 outside 220 to 880 Hz, a range that
/// holds historical pitches.
pub(crate) fn check_a4(a4_hz: f64) -> Result<(), Error> {
    if (220.0..=880.0).contains(&a4_hz) {
        Ok(())
    } else {
        Err(Error::InvalidA4(a4_hz))
    }
}

fn invalid_key(key: u8) -> Error {
    Error::InvalidKey { key, at: None }
}

fn invalid(line: usize, what: &'static str) -> Error {
    Error::InvalidTuning { line, what }
}

fn check_offsets(offsets: &[f64; 12]) -> Result<(), Error> {
    match offsets.iter().position(|o| !o.is_finite()) {
        Some(at) => Err(invalid(at + 1, "offset not finite")),
        None => Ok(()),
    }
}

impl Scala {
    fn hz(&self, key: u8, a4_hz: f64) -> Result<f64, Error> {
        let (degree, reference, reference_hz) = match &self.map {
            KeyMap::Default if self.pitches.len() == 12 => (i64::from(key) - 60, 9, a4_hz),
            KeyMap::Default => (i64::from(key) - 60, 0, key_hz(60, 0.0, a4_hz)),
            KeyMap::Kbm(kbm) => {
                let degree = kbm.degree(key).ok_or(invalid_key(key))?;
                (degree, kbm.reference.0, kbm.reference.1)
            }
        };
        let cents = self.cents_of(degree) - self.cents_of(reference);
        Ok(reference_hz * 2f64.powf(cents / 1200.0))
    }

    /// The cents of `degree` above degree 0, periods included.
    fn cents_of(&self, degree: i64) -> f64 {
        let n = self.pitches.len() as i64;
        let (periods, step) = (degree.div_euclid(n), degree.rem_euclid(n));
        let within = match step {
            0 => 0.0,
            step => self.pitches[step as usize - 1],
        };
        periods as f64 * self.pitches[n as usize - 1] + within
    }
}

impl Kbm {
    /// The degree `key` plays, if the map plays it.
    fn degree(&self, key: u8) -> Option<i64> {
        if key < self.first || key > self.last {
            return None;
        }
        degree_of(
            key,
            self.middle,
            self.octave_degree,
            self.size,
            &self.mapping,
        )
    }
}

/// The degree of `key`; within 128 × 2^31 + 2^31 of 0, as `octave_degree`
/// and the degrees of `mapping` are within 2^31.
fn degree_of(
    key: u8,
    middle: u8,
    octave_degree: i64,
    size: i64,
    mapping: &[Option<i64>],
) -> Option<i64> {
    let offset = i64::from(key) - i64::from(middle);
    if size == 0 {
        return Some(offset);
    }
    let entry = (*mapping.get(offset.rem_euclid(size) as usize)?)?;
    Some(offset.div_euclid(size) * octave_degree + entry)
}

/// The lines of a Scala text that are not comments, numbered from 1.
struct Lines<'a> {
    lines: core::iter::Enumerate<core::str::Lines<'a>>,
    end: usize,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Lines<'a> {
        Lines {
            lines: text.lines().enumerate(),
            end: text.lines().count() + 1,
        }
    }

    /// The next line, blank lines skipped where `blank` is false, with
    /// its number; `missing` at the line after the last if there is none.
    fn next(&mut self, blank: bool, missing: &'static str) -> Result<(usize, &'a str), Error> {
        self.lines
            .by_ref()
            .map(|(i, line)| (i + 1, line.trim()))
            .find(|(_, line)| !line.starts_with('!') && (blank || !line.is_empty()))
            .ok_or(invalid(self.end, missing))
    }
}

/// The first word of a line.
fn first_word(line: &str) -> &str {
    line.split_whitespace().next().unwrap_or("")
}

fn whole((line, text): (usize, &str), what: &'static str) -> Result<i64, Error> {
    first_word(text).parse().map_err(|_| invalid(line, what))
}

/// A whole number of 32 bits: a degree of a keyboard map.
fn degree((line, text): (usize, &str), what: &'static str) -> Result<i64, Error> {
    first_word(text)
        .parse::<i32>()
        .map(i64::from)
        .map_err(|_| invalid(line, what))
}

fn parse_scl(scl: &str) -> Result<Vec<f64>, Error> {
    let mut lines = Lines::new(scl);
    lines.next(true, "scl: no description")?;
    let entry = lines.next(false, "scl: no count")?;
    let count = usize::try_from(whole(entry, "scl: count not a whole number")?)
        .ok()
        .filter(|&count| count > 0)
        .ok_or(invalid(entry.0, "scl: count not above 0"))?;
    let mut pitches = Vec::with_capacity(count.min(1024));
    let mut last = 0;
    for _ in 0..count {
        let (line, text) = lines.next(false, "scl: fewer pitches than its count")?;
        pitches.push(pitch_cents(first_word(text)).ok_or(invalid(line, "scl: not a pitch"))?);
        last = line;
    }
    if pitches[count - 1] <= 0.0 {
        return Err(invalid(last, "scl: period not above 0 cents"));
    }
    Ok(pitches)
}

/// A pitch of a `.scl` line in cents: cents where it has a point, else a
/// ratio of positive whole numbers, or one whole number.
fn pitch_cents(word: &str) -> Option<f64> {
    if word.contains('.') {
        return word.parse::<f64>().ok().filter(|c| c.is_finite());
    }
    let (p, q) = word.split_once('/').unwrap_or((word, "1"));
    let (p, q): (u64, u64) = (p.parse().ok()?, q.parse().ok()?);
    if p == 0 || q == 0 {
        return None;
    }
    Some(1200.0 * (p as f64 / q as f64).ln() / LN_2)
}

fn parse_kbm(kbm: &str, pitches: &[f64]) -> Result<Kbm, Error> {
    let mut lines = Lines::new(kbm);
    let entry = lines.next(false, "kbm: no size")?;
    let size = whole(entry, "kbm: size not a whole number")?;
    if !(0..=i64::from(i32::MAX)).contains(&size) {
        return Err(invalid(entry.0, "kbm: size below 0 or not of 32 bits"));
    }
    let mut key = |missing, what| -> Result<(usize, u8), Error> {
        let entry = lines.next(false, missing)?;
        let key = u8::try_from(whole(entry, what)?)
            .ok()
            .filter(|&key| key <= MAX_KEY)
            .ok_or(invalid(entry.0, what))?;
        Ok((entry.0, key))
    };
    let (_, first) = key("kbm: no first key", "kbm: first key not a key")?;
    let (_, last) = key("kbm: no last key", "kbm: last key not a key")?;
    let (_, middle) = key("kbm: no middle key", "kbm: middle key not a key")?;
    let (reference_line, reference_key) =
        key("kbm: no reference key", "kbm: reference key not a key")?;
    let (line, text) = lines.next(false, "kbm: no reference Hz")?;
    let reference_hz = first_word(text)
        .parse::<f64>()
        .ok()
        .filter(|hz| hz.is_finite() && *hz > 0.0)
        .ok_or(invalid(line, "kbm: reference Hz not above 0"))?;
    let octave_degree = degree(
        lines.next(false, "kbm: no octave degree")?,
        "kbm: octave degree not a whole number",
    )?;
    let octave_degree = if octave_degree == 0 {
        pitches.len() as i64
    } else {
        octave_degree
    };
    let mut mapping = Vec::new();
    for _ in 0..size {
        let Ok(entry) = lines.next(false, "") else {
            break;
        };
        mapping.push(match first_word(entry.1) {
            "x" | "X" => None,
            _ => Some(degree(entry, "kbm: mapping not a degree or x")?),
        });
    }
    let reference = degree_of(reference_key, middle, octave_degree, size, &mapping)
        .ok_or(invalid(reference_line, "kbm: reference key not mapped"))?;
    Ok(Kbm {
        first,
        last,
        middle,
        reference: (reference, reference_hz),
        octave_degree,
        size,
        mapping,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: f64 = 440.0;

    #[test]
    fn tunes_equal_and_by_twelve_offsets() {
        let equal = TuningTable::equal();
        assert_eq!(equal.hz(69, A4), Ok(440.0));
        assert_eq!(equal.hz(57, A4), Ok(220.0));
        assert_eq!(equal.hz(60, 442.0), Ok(key_hz(60, 0.0, 442.0)));
        assert_eq!(equal.cents(61, A4), Ok(0.0));
        let mut offsets = [0.0; 12];
        offsets[4] = -13.7;
        let twelve = TuningTable::twelve(offsets);
        assert_eq!(twelve.hz(64, A4), Ok(key_hz(64, -13.7, A4)));
        assert_eq!(twelve.hz(76, A4), Ok(key_hz(76, -13.7, A4)));
        assert_eq!(twelve.cents(52, A4), Ok(-13.7));
        assert_eq!(twelve.hz(65, A4), equal.hz(65, A4));
        for table in [equal, twelve] {
            assert_eq!(
                table.hz(128, A4),
                Err(Error::InvalidKey { key: 128, at: None })
            );
        }
        offsets[11] = f64::NAN;
        let broken = TuningTable::twelve(offsets);
        let error = Err(invalid(12, "offset not finite"));
        assert_eq!(broken.hz(60, A4), error.clone());
        assert_eq!(broken.cents(60, A4), error);
    }

    const MEANTONE: &str = "! meantone.scl\n!\nQuarter-comma meantone\n 12\n!\n76.04900\n193.15686\n310.26371\n5/4\n503.42157\n579.47057\n696.57843\n25/16\n889.73529\n1006.84314\n1082.89214\n2/1\n";

    #[test]
    fn reads_scala_scales() {
        let table = TuningTable::scala(MEANTONE, None).unwrap();
        assert_eq!(table.hz(69, A4), Ok(440.0));
        let close = |got: f64, want: f64| (got - want).abs() < 1e-9 * want;
        // Degree 0 on key 60, A4 = 440 Hz at degree 9 (889.73529 cents).
        let c4 = 440.0 * 2f64.powf(-889.73529 / 1200.0);
        assert!(close(table.hz(60, A4).unwrap(), c4));
        assert!(close(table.hz(72, A4).unwrap(), 2.0 * c4));
        assert!(close(table.hz(64, A4).unwrap(), 1.25 * c4));
        assert!(close(table.hz(48, A4).unwrap(), c4 / 2.0));
        let cents = 1200.0 * (table.hz(64, A4).unwrap() / key_hz(64, 0.0, A4)).ln() / LN_2;
        assert_eq!(table.cents(64, A4), Ok(cents));
        assert!((cents - (386.31371 - 389.73529)).abs() < 1e-4);
        let huge = TuningTable::scala("huge\n1\n1.0e308\n", None).unwrap();
        for key in [59, 61] {
            assert_eq!(huge.hz(key, A4), Err(invalid_key(key)));
            assert_eq!(huge.cents(key, A4), Err(invalid_key(key)));
        }
        assert_eq!(TuningTable::equal().hz(60, 0.0), Err(Error::InvalidA4(0.0)));
        assert_eq!(TuningTable::equal().hz(69, 220.0), Ok(220.0));
        assert_eq!(TuningTable::equal().hz(69, 880.0), Ok(880.0));
        for a4 in [220f64.next_down(), 880f64.next_up()] {
            assert_eq!(TuningTable::equal().hz(69, a4), Err(Error::InvalidA4(a4)));
        }
        // A scale of other than 12 notes: key 60 at C4 in equal temperament.
        let edo19 = TuningTable::scala("19-EDO\n1\n63.157894736842105\n", None).unwrap();
        let equal_c4 = key_hz(60, 0.0, A4);
        assert_eq!(edo19.hz(60, A4), Ok(equal_c4));
        assert!(close(edo19.hz(79, A4).unwrap(), 2.0 * equal_c4));
        assert!(close(
            edo19.hz(65, A4).unwrap(),
            equal_c4 * 2f64.powf(5.0 / 19.0)
        ));
        let equal = TuningTable::scala("equal\n1\n100.0\n", None).unwrap();
        for key in [0, 33, 60, 69, 127] {
            assert!(
                close(equal.hz(key, A4).unwrap(), key_hz(key, 0.0, A4)),
                "{key}"
            );
        }
    }

    #[test]
    fn maps_keys_by_a_keyboard_map() {
        // Keys 60 to 72 only, a white-key mapping of a 12-note scale, with
        // C4 at 261 Hz and every other key left out.
        let kbm =
            "! white keys\n12\n60\n72\n60\n60\n261.0\n12\n0\nx\n2\nx\n4\n5\nx\n7\nx\n9\nx\n11\n";
        let table = TuningTable::scala(MEANTONE, Some(kbm)).unwrap();
        assert_eq!(table.hz(60, A4), Ok(261.0));
        assert_eq!(table.hz(60, 415.0), Ok(261.0));
        assert_eq!(table.hz(72, A4), Ok(522.0));
        let third = pitch_cents("5/4").unwrap();
        assert_eq!(table.hz(64, A4), Ok(261.0 * 2f64.powf(third / 1200.0)));
        for key in [59, 61, 73] {
            assert_eq!(table.hz(key, A4), Err(Error::InvalidKey { key, at: None }));
        }
        let degrees: String = (0..70).map(|degree| format!("{degree}\n")).collect();
        let full = format!("128\n0\n127\n0\n69\n440.0\n128\n{degrees}");
        let table = TuningTable::scala("equal\n1\n100.0\n", Some(&full)).unwrap();
        assert_eq!(table.hz(69, A4), Ok(440.0));
        assert_eq!(table.hz(70, A4), Err(invalid_key(70)));
        let upper = "2\n0\n127\n60\n60\n440.0\n12\n0\nX\n";
        let table = TuningTable::scala(MEANTONE, Some(upper)).unwrap();
        assert_eq!(table.hz(61, A4), Err(invalid_key(61)));
        let linear = "0\n0\n127\n60\n69\n440.0\n0\n";
        let table = TuningTable::scala("equal\n1\n100.0\n", Some(linear)).unwrap();
        assert_eq!(table.hz(69, A4), Ok(440.0));
        assert!(
            (table.cents(81, 415.0).unwrap() - 1200.0 * (440.0f64 / 415.0).log2()).abs() < 1e-9
        );
    }

    #[test]
    fn finds_a4_as_tuned() {
        let equal = TuningTable::equal();
        assert_eq!((equal.a4(440.0), equal.a4(415.0)), (440.0, 415.0));
        assert_eq!(
            (equal.keys(440.0), equal.keys(415.0).is_some()),
            (None, true)
        );
        let at_415 = "0\n0\n127\n60\n69\n415.0\n0\n";
        let semitones = "equal\n1\n100.0\n";
        let mapped = TuningTable::scala(semitones, Some(at_415)).unwrap();
        assert_eq!(mapped.a4(440.0), 415.0);
        assert_eq!(mapped.keys(440.0), equal.keys(415.0));
        let few = "0\n60\n72\n60\n69\n415.0\n0\n";
        let few = TuningTable::scala(semitones, Some(few)).unwrap();
        assert_eq!(few.a4(440.0), 415.0);
        let edo19 = TuningTable::scala("19-EDO\n1\n63.157894736842105\n", None).unwrap();
        assert_eq!(edo19.a4(432.0), 432.0);
    }

    #[test]
    fn names_the_line_it_cannot_read() {
        let scl = |text| TuningTable::scala(text, None);
        let at = |line, what| Err(Error::InvalidTuning { line, what });
        assert_eq!(scl(""), at(1, "scl: no description"));
        assert_eq!(scl("! c\nname\n"), at(3, "scl: no count"));
        assert_eq!(
            scl("name\ntwelve\n"),
            at(2, "scl: count not a whole number")
        );
        assert_eq!(scl("name\n0\n"), at(2, "scl: count not above 0"));
        assert_eq!(
            scl("name\n2\n100.0\n"),
            at(4, "scl: fewer pitches than its count")
        );
        assert_eq!(scl("name\n2\n100.0\n\n3/0\n"), at(5, "scl: not a pitch"));
        assert_eq!(
            scl("name\n1\n-2.0\n"),
            at(3, "scl: period not above 0 cents")
        );
        assert_eq!(scl("name\n1\n1.0e400\n"), at(3, "scl: not a pitch"));
        let kbm = |text| TuningTable::scala(MEANTONE, Some(text));
        assert_eq!(
            kbm("12\n60\n72\n60\n60\n0\n"),
            at(6, "kbm: reference Hz not above 0")
        );
        assert_eq!(kbm("12\n60\n128\n"), at(3, "kbm: last key not a key"));
        assert_eq!(
            kbm("2\n0\n127\n60\n61\n440.0\n12\n0\nx\n"),
            at(5, "kbm: reference key not mapped")
        );
        assert_eq!(
            kbm("2\n0\n127\n60\n60\n440.0\n"),
            at(7, "kbm: no octave degree")
        );
        assert_eq!(
            kbm("1\n0\n127\n60\n61\n440.0\n1\n9223372036854775807\n"),
            at(8, "kbm: mapping not a degree or x")
        );
        assert_eq!(
            kbm("1\n0\n127\n60\n60\n440.0\n-9223372036854775808\n0\n"),
            at(7, "kbm: octave degree not a whole number")
        );
        assert_eq!(
            kbm("2\n0\n127\n60\n60\n440.0\n12\n0\ny\n"),
            at(9, "kbm: mapping not a degree or x")
        );
    }
}
