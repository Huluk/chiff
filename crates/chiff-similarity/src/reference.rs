//! The reference file: one case a line, its measures as decimals,
//! tab-separated; lines starting with `#` are comments.

use crate::measure::Measures;

/// The column names, the header's last line.
pub const COLUMNS: &str = "#case\tlength_ms\tpeak_db\tlevel_db\tonset_ms\tcentroid_hz\tpitches_hz\t\
                           partials_db\tbelow_db\tbands_db\tfnv";

fn list(values: &[f64]) -> String {
    if values.is_empty() {
        return "-".to_string();
    }
    values
        .iter()
        .map(|v| format!("{v:.6}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// The line of case `name`; an error where a measure is missing or the
/// sound clips or is not finite, as no reference may.
pub fn line(name: &str, m: &Measures) -> Result<String, String> {
    let lists = [&m.pitches, &m.partials, &m.below, &m.bands];
    let values = [
        m.length_ms,
        m.peak_db,
        m.level_db,
        m.onset_ms,
        m.centroid_hz,
    ];
    if !m.finite
        || !values
            .iter()
            .chain(lists.iter().copied().flatten())
            .all(|v| v.is_finite())
    {
        return Err(format!("{name}: a measure missing or samples not finite"));
    }
    if m.peak_db > 0.0 {
        return Err(format!("{name}: clips, at {:+.2} dBFS", m.peak_db));
    }
    Ok(format!(
        "{name}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{:.6}\t{}\t{}\t{}\t{}\t{:016x}",
        m.length_ms,
        m.peak_db,
        m.level_db,
        m.onset_ms,
        m.centroid_hz,
        list(&m.pitches),
        list(&m.partials),
        list(&m.below),
        list(&m.bands),
        m.hash
    ))
}

/// The header of set `set`'s file, `note` saying how it was made; an
/// error if `note` breaks the line.
pub fn header(set: &str, note: &str, rate: u32) -> Result<String, String> {
    if note.contains(['\n', '\r']) {
        return Err("the note must fit on one line".to_string());
    }
    Ok(format!(
        "# chiff-similarity references, set {set} (crates/chiff-similarity/README.md).\n\
         # Made: {note}\n\
         # Each case rendered at its own rate (default {rate} Hz), measured by measure.rs.\n\
         {COLUMNS}\n"
    ))
}

/// The cases of `text` with their measures, in order.
pub fn parse(text: &str) -> Result<Vec<(String, Measures)>, String> {
    let number = |field: &str| match field.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(format!("not a finite number: {field}")),
    };
    let numbers = |field: &str| {
        if field == "-" {
            return Ok(Vec::new());
        }
        field.split(',').map(number).collect::<Result<Vec<_>, _>>()
    };
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() != 11 {
                return Err(format!("want 11 fields: {l}"));
            }
            let measures = Measures {
                length_ms: number(f[1])?,
                peak_db: number(f[2])?,
                level_db: number(f[3])?,
                onset_ms: number(f[4])?,
                centroid_hz: number(f[5])?,
                pitches: numbers(f[6])?,
                partials: numbers(f[7])?,
                below: numbers(f[8])?,
                bands: numbers(f[9])?,
                finite: true,
                hash: u64::from_str_radix(f[10], 16).map_err(|_| format!("not hex: {}", f[10]))?,
            };
            Ok((f[0].to_string(), measures))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_writes_and_refuses_the_rest() {
        let m = Measures {
            length_ms: 1000.0,
            peak_db: -6.5,
            level_db: -20.25,
            onset_ms: 12.0,
            pitches: vec![440.125, 220.0],
            partials: vec![-1.5, -20.0],
            below: vec![-80.0, -70.0],
            centroid_hz: 1234.5,
            bands: vec![-3.0, -40.5],
            finite: true,
            hash: 0x0123_4567_89ab_cdef,
        };
        let text = format!(
            "{}{}\n",
            header("s", "a test", 44_100).unwrap(),
            line("a", &m).unwrap()
        );
        let read = parse(&text).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].0, "a");
        assert_eq!(read[0].1, m);
        let none = Measures {
            pitches: Vec::new(),
            partials: Vec::new(),
            below: Vec::new(),
            ..m.clone()
        };
        assert!(
            parse(&line("b", &none).unwrap()).unwrap()[0]
                .1
                .pitches
                .is_empty()
        );

        let refused = [
            Measures {
                onset_ms: f64::NAN,
                ..m.clone()
            },
            Measures {
                finite: false,
                ..m.clone()
            },
            Measures {
                peak_db: 0.5,
                ..m.clone()
            },
        ];
        for bad in &refused {
            assert!(line("c", bad).is_err(), "{bad:?}");
        }
        assert!(header("s", "two\nlines", 44_100).is_err());

        let good = line("d", &m).unwrap();
        let fields: Vec<&str> = good.split('\t').collect();
        for (at, bad) in [(1, "NaN"), (7, "x"), (10, "xyz")] {
            let mut f = fields.clone();
            f[at] = bad;
            assert!(parse(&f.join("\t")).is_err(), "{bad}");
        }
        assert!(parse(&fields[..10].join("\t")).is_err());
    }
}
