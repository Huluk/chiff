//! The recipe of the chords `chiff::arrange` finds; see its README.

mod fit;
mod keys;
mod score;
mod scores;
mod songs;
mod split;
mod xml;

use std::fmt::Write;
use std::path::Path;
use std::process::{Command, ExitCode};

use chiff::arrange::tuning::{TABLES, Tables};
use chiff_tune::inputs::Inputs;
use chiff_tune::{Error, Result, Workspace};

use crate::fit::{Prior, numbers};
use crate::songs::Song;

const OUTPUT: &str = "crates/chiff/src/arrange/chord_tables.rs";
const FOLDS: usize = 6;

/// The fewest clear chords of a song fitted to.
const FEWEST: usize = 8;

/// Where less of a melody is on notes of its chords, they are not its own: 60 to
/// 100 % are.
const WRONG: f64 = 0.5;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[&str]) -> Result<bool> {
    let ws = Workspace::here();
    let dir = ws.root.join("tuning/chords");
    let inputs = Inputs::load(&dir.join("inputs.toml"))?;
    let prior = Prior::of(&inputs)?;
    match args {
        ["cross"] => {
            println!("songs of composers left out:");
            tell(&score::crossed(&tuning_songs(&dir)?, FOLDS, &prior)?);
        }
        ["emit", "--refit"] => {
            let mut tables = fitted(&dir, &prior)?;
            write(&ws.root.join(OUTPUT), &mut tables)?;
            println!("written: {OUTPUT}");
        }
        ["check"] => return check(&mut fitted(&dir, &prior)?, &inputs),
        ["test"] => {
            println!("songs kept apart:");
            let songs = test_songs(&dir)?;
            tell(&score::by_kind(&TABLES, &songs.iter().collect::<Vec<_>>())?);
        }
        ["keys"] => {
            println!("songs fitted to, and those from PDMX:");
            let songs = tuning_songs(&dir)?;
            keys::tell(&songs)?;
            keys::tell_openings(&songs)?;
            println!("songs kept apart:");
            keys::tell(&test_songs(&dir)?)?;
        }
        ["read", list, scores] => read(Path::new(list), Path::new(scores))?,
        ["split", list] => split::split(&dir, Path::new(list))?,
        _ => {
            return Err(Error::new(
                "usage: tune-chords cross | emit --refit | check | test | keys \
                 | read LIST.tsv SCORES | split LIST.tsv",
            ));
        }
    }
    Ok(true)
}

/// Reads the songs of `list` from their MusicXML files in the directory `scores`:
/// writes `list` anew with their modes and metres, without those of no use here,
/// and their text file beside it.
fn read(list: &Path, scores: &Path) -> Result<()> {
    let failed = |path: &Path, e: std::io::Error| Error::new(format!("{}: {e}", path.display()));
    let about = std::fs::read_to_string(list).map_err(|e| failed(list, e))?;
    let mut lines = about.lines();
    let mut kept = format!("{}\n", lines.next().unwrap_or_default());
    let mut texts = Vec::new();
    for line in lines {
        let mut columns: Vec<String> = line.split('\t').map(str::to_owned).collect();
        let Some(file) = columns.get(6).map(|file| scores.join(file)) else {
            return Err(Error::new(format!(
                "{}: too few columns: {line}",
                list.display()
            )));
        };
        let text = std::fs::read_to_string(&file).map_err(|e| failed(&file, e))?;
        match scores::read(&text) {
            Ok(sheet) if sheet.held < WRONG => println!("{}: chords of another key", columns[2]),
            Ok(sheet) => {
                columns[3] = sheet.mode.to_owned();
                columns[4] = sheet.metre;
                columns[5] = if sheet.clear >= FEWEST { "yes" } else { "no" }.to_owned();
                kept += &format!("{}\n", columns.join("\t"));
                texts.push(sheet.text);
            }
            Err(why) => println!("{}: {why}", columns[2]),
        }
    }
    let to = list.with_extension("txt");
    std::fs::write(&to, texts.join("\n")).map_err(|e| failed(&to, e))?;
    std::fs::write(list, kept).map_err(|e| failed(list, e))
}

fn tuning_songs(dir: &Path) -> Result<Vec<Song>> {
    let mut songs = songs::load(dir, "train")?;
    songs.extend(songs::load(dir, "sheets-train")?);
    Ok(songs)
}

fn test_songs(dir: &Path) -> Result<Vec<Song>> {
    let mut songs = songs::load(dir, "test")?;
    songs.extend(songs::load(dir, "sheets-test")?);
    Ok(songs)
}

fn tell(scores: &[score::Score]) {
    for (kind, score) in fit::KINDS.iter().zip(scores) {
        println!("  {kind}: {score}");
    }
}

fn fitted(dir: &Path, prior: &Prior) -> Result<Tables> {
    let songs = tuning_songs(dir)?;
    let counts = |song: &&Song| song.counted && prior.weight(song) > 0.0;
    let counted: Vec<&Song> = songs.iter().filter(counts).collect();
    let tables = fit::fit(&counted, prior);
    println!("the {} songs fitted to:", counted.len());
    tell(&score::by_kind(&tables, &counted)?);
    Ok(tables)
}

fn check(tables: &mut Tables, inputs: &Inputs) -> Result<bool> {
    let mut shipped = TABLES.clone();
    let (mut count, mut outside) = (0, 0);
    for ((name, shipped), (_, fitted)) in numbers(&mut shipped).iter().zip(numbers(tables)) {
        count += 1;
        if !inputs.tolerance(name)?.holds(**shipped, *fitted) {
            outside += 1;
            println!("{name}: {shipped} shipped, {fitted} fitted");
        }
    }
    for (name, shipped) in keys::BY_HAND {
        count += 1;
        let given = inputs.limit(name)?.number()?;
        if shipped != given {
            outside += 1;
            println!("{name}: {shipped} shipped, {given} in inputs.toml");
        }
    }
    println!("{count} numbers, {outside} outside their tolerance");
    Ok(outside == 0)
}

fn write(path: &Path, tables: &mut Tables) -> Result<()> {
    let mut text = String::from(
        "//! Generated by `tuning/chords` (`emit --refit`), do not edit. Fitted to songs of the
//! OpenScore Lieder Corpus and the Public Domain Song Anthology, all of them CC0 (see
//! `CREDITS.md`).

use crate::arrange::chain::{OfKey, OfMode, Tables};

#[allow(clippy::approx_constant)]
pub static TABLES: Tables = ",
    );
    let _ = write!(text, "{tables:?};");
    let failed = |e: std::io::Error| Error::new(format!("{}: {e}", path.display()));
    std::fs::write(path, text).map_err(failed)?;
    let formatted = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .arg(path)
        .status();
    if formatted.is_ok_and(|status| status.success()) {
        Ok(())
    } else {
        Err(Error::new("rustfmt failed"))
    }
}
