//! Turns the data files into the organ's stops (`$OUT_DIR/stops.rs`).

use std::fmt::Write as _;
use std::path::Path;
use std::{env, fs};

const STOPS: [&str; 10] = [
    "gedackt_8",
    "principal_8",
    "octave_4",
    "quint_2_2_3",
    "superoctave_2",
    "mixture_iv",
    "trumpet_8",
    "oboe_8",
    "bourdon_16",
    "flute_4",
];

fn main() {
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("data");
    let read = |name: &str| {
        let path = dir.join(name);
        println!("cargo::rerun-if-changed={}", path.display());
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        text.lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| line.split('\t').map(str::to_owned).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    };
    let mut out = String::new();
    writeln!(out, "/// The organ's stops, from the data files.").unwrap();
    writeln!(
        out,
        "pub static STOPS: chiff::OrganStops = chiff::OrganStops::new("
    )
    .unwrap();
    writeln!(out, "{},", flue(&read("principal.tsv"))).unwrap();
    for name in [
        "GEDACKT",
        "OCTAVE",
        "QUINT",
        "SUPEROCTAVE",
        "BOURDON",
        "FLUTE",
    ] {
        writeln!(out, "flues::{name},").unwrap();
    }
    for name in ["trumpet", "oboe"] {
        writeln!(out, "{},", reed(&read(&format!("{name}.tsv")))).unwrap();
    }
    let ranks = read("ranks.tsv");
    let levels: Vec<String> = STOPS
        .iter()
        .map(|stop| {
            let row = ranks
                .iter()
                .find(|row| row[0] == *stop)
                .unwrap_or_else(|| panic!("ranks.tsv: no {stop}"));
            format!("&[{}]", numbers(&row[1]))
        })
        .collect();
    assert_eq!(ranks.len(), STOPS.len(), "ranks.tsv: a stop not known");
    writeln!(out, "[{}],", levels.join(", ")).unwrap();
    let puff: Vec<String> = read("chiff.tsv")
        .iter()
        .map(|row| format!("({}, {})", note(&row[0]), number(&row[1])))
        .collect();
    writeln!(out, "&[{}],", puff.join(", ")).unwrap();
    writeln!(out, "swell::CLOSED,").unwrap();
    writeln!(out, "CREDITS,").unwrap();
    writeln!(out, ");").unwrap();
    let path = Path::new(&env::var("OUT_DIR").unwrap()).join("stops.rs");
    fs::write(path, out).unwrap();
}

fn number(field: &str) -> String {
    let value: f64 = field
        .parse()
        .unwrap_or_else(|_| panic!("not a number: {field}"));
    assert!(value.is_finite(), "not finite: {field}");
    format!("{value:?}")
}

fn numbers(field: &str) -> String {
    field.split(',').map(number).collect::<Vec<_>>().join(", ")
}

fn note(field: &str) -> i32 {
    field
        .parse()
        .unwrap_or_else(|_| panic!("not a note: {field}"))
}

/// The rows of `kind` in `rows` as `&[(note, &[values])]`.
fn by_note(rows: &[Vec<String>], kind: &str) -> String {
    let found: Vec<String> = rows
        .iter()
        .filter(|row| row[0] == kind)
        .map(|row| format!("({}, &[{}])", note(&row[1]), numbers(&row[2])))
        .collect();
    assert!(!found.is_empty(), "no {kind} rows");
    format!("&[{}]", found.join(", "))
}

fn flue(rows: &[Vec<String>]) -> String {
    let broad: Vec<String> = rows
        .iter()
        .filter(|row| row[0] == "broad")
        .map(|row| format!("({}, {})", note(&row[1]), number(&row[2])))
        .collect();
    format!(
        "chiff::organ_data::FlueVoice::new({}, &[{}], {})",
        by_note(rows, "harmonics"),
        broad.join(", "),
        by_note(rows, "leads"),
    )
}

fn reed(rows: &[Vec<String>]) -> String {
    let levels = rows
        .iter()
        .find(|row| row[0] == "levels")
        .expect("levels row");
    let onset: Vec<String> = rows
        .iter()
        .filter(|row| row[0] == "onset")
        .map(|row| {
            format!(
                "chiff::organ_data::ReedOnsetRow::new({}, &[{}], &[{}], &[{}], &[{}], {}, {}, {})",
                note(&row[1]),
                numbers(&row[2]),
                numbers(&row[3]),
                numbers(&row[4]),
                numbers(&row[5]),
                number(&row[6]),
                number(&row[7]),
                number(&row[8]),
            )
        })
        .collect();
    format!(
        "chiff::organ_data::ReedVoice::new({}, &[{}], &[{}], {}, {})",
        by_note(rows, "harmonics"),
        numbers(&levels[1]),
        onset.join(", "),
        by_note(rows, "flicker"),
        by_note(rows, "noise"),
    )
}
