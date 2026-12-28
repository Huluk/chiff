//! The recipe of the harpsichord's ornaments; see its README.

mod fit;
mod play;

use std::io::Write as _;
use std::process::{Command, ExitCode, Stdio};

use chiff::arrange::tuning::{Odds, Written, way};
use chiff_tune::score::{self, Piece, Sign};
use chiff_tune::{Error, Result, Workspace};

use crate::fit::{Composer, KINDS, Kind, Place, fit};
use crate::play::{Plain, plain, played};

/// What `chiff::arrange` takes from it.
const TABLE: &str = "crates/chiff/src/arrange/harpsichord_tables.rs";
const MELODIES: &str = "tuning/harpsichord-ornaments/melodies.txt";

/// How firmly the odds are held to 0: of the tenfold steps and those between, the one
/// that finds the signs of a piece best from those of the others (`count`).
const RIDGE: f64 = 4.0;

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
    let pieces = score::read(&std::fs::read_to_string(ws.root.join(MELODIES))?)?;
    let (lower, upper): (Vec<Piece>, Vec<Piece>) = pieces.into_iter().partition(|p| p.lower);
    match args {
        ["count"] => {
            count(&upper)?;
            Ok(true)
        }
        ["emit", "--refit"] => {
            let (written, tunes) = fitted(&upper)?;
            std::fs::write(ws.root.join(TABLE), table(&written, bass(&lower))?)?;
            println!("written: {TABLE}");
            compare(&written, &tunes);
            Ok(true)
        }
        ["check"] => {
            let (written, tunes) = fitted(&upper)?;
            let same =
                std::fs::read_to_string(ws.root.join(TABLE))? == table(&written, bass(&lower))?;
            println!(
                "{TABLE}: {}",
                if same { "as fitted" } else { "not as fitted" }
            );
            Ok(compare(&written, &tunes) && same)
        }
        _ => Err(Error::new(
            "usage: tune-harpsichord-ornaments count | emit --refit | check",
        )),
    }
}

/// Whether something is so of a note.
type Tells = fn(&Place) -> bool;

/// The signs of each piece, and how well those of a piece are found from the others'.
fn count(pieces: &[Piece]) -> Result<()> {
    let mut each = Vec::new();
    for piece in pieces {
        let Plain { places, turns, .. } = plain(piece)?;
        let of = |kind| places.iter().filter(|p| p.written == Some(kind)).count();
        let [trills, small, mordents] = KINDS.map(of);
        println!(
            "{}: {} notes stand out, {trills} with a trill, {small} with a small note, \
             {mordents} with a mordent, {turns} with a turn",
            piece.title,
            places.len(),
        );
        each.push(places);
    }
    let all = each.concat();
    let tells: [(&str, Tells); 5] = [
        ("all", |_| true),
        ("after a short note", |place| place.after_short),
        ("in a slow piece", |place| place.slow),
        ("where a phrase closes", |place| place.closes > 0.0),
        ("after a note with a sign", |place| place.in_a_row),
    ];
    for (name, tells) in tells {
        for (name, places) in [(name, true), ("  else", false)]
            .map(|(name, is)| {
                let places = all.iter().filter(|place| tells(place) == is);
                (name, places.collect::<Vec<_>>())
            })
            .into_iter()
            .filter(|(_, places)| !places.is_empty())
        {
            let of = |kind| places.iter().filter(|p| p.written == Some(kind)).count();
            println!(
                "{name}: {} notes, {:?} {:?}",
                places.len(),
                KINDS,
                KINDS.map(of)
            );
        }
    }
    for ridge in [0.4, 1.0, 2.0, 4.0, 10.0, 20.0, 40.0, 1000.0] {
        let left_out = |i: usize| {
            let others = each.iter().enumerate().filter(|(j, _)| *j != i);
            let others: Vec<Place> = others.flat_map(|(_, places)| places.clone()).collect();
            fit(&others, ridge).surprise(&each[i]) * each[i].len() as f64
        };
        let sum: f64 = (0..each.len()).map(left_out).sum();
        println!("held by {ridge}: {:.3} a note", sum / all.len() as f64);
    }
    Ok(())
}

fn hundredth(x: f64) -> f64 {
    // No -0.0.
    (x * 100.0).round() / 100.0 + 0.0
}

/// What an ornament costs where its odds alone decide, and where there is none: as in
/// `galant.rs`, which adds 1.
const EVEN: f64 = -1.0;
const NONE: f64 = 6.0;

/// How often the odds of each kind are moved by how many chiff plays too few or too many:
/// it looks for the best of the whole tune, and leaves out what does not fit a length or
/// a chord. After so many each comes as often as written, but for [`NEAR`].
const ROUNDS: usize = 8;

/// The composers whose pieces have as many signs as chiff plays at an amount of 1, and at
/// a half.
const RICH: [Composer; 1] = [Composer::Couperin];
const SPARE: [Composer; 2] = [Composer::Rameau, Composer::Bach];

fn fitted(pieces: &[Piece]) -> Result<(Written, Vec<Plain>)> {
    let tunes = pieces.iter().map(plain).collect::<Result<Vec<Plain>>>()?;
    let places: Vec<Place> = tunes.iter().flat_map(|tune| tune.places.clone()).collect();
    let fitted = fit(&places, RIDGE);
    let mut written = Written {
        prices: [
            (0.0, NONE),
            (0.25, 0.0),
            (0.5, EVEN),
            (0.75, EVEN),
            (1.0, EVEN),
        ],
        trill: fitted.odds(Kind::Trill),
        small_note: fitted.odds(Kind::SmallNote),
        mordent: fitted.odds(Kind::Mordent),
        in_a_row: fitted.in_a_row(),
        again: fitted.again(),
    };
    // First as Rameau and Bach, then what Couperin has more.
    for (whose, amount) in [(&SPARE[..], 0.5), (&RICH[..], 1.0)] {
        let wrote = sums(&wrote(&tunes, whose));
        for _ in 0..ROUNDS {
            let plays = sums(&plays(&tunes, whose, &written, amount));
            for kind in KINDS {
                let more = ((wrote[kind as usize] + 0.5) / (plays[kind as usize] + 0.5)).ln();
                let odds = match kind {
                    Kind::Trill => &mut written.trill,
                    Kind::SmallNote => &mut written.small_note,
                    Kind::Mordent => &mut written.mordent,
                };
                let odds = if amount < 1.0 {
                    &mut odds.from
                } else {
                    &mut odds.rich
                };
                odds.iter_mut().for_each(|odds| *odds += more);
            }
        }
    }
    for odds in [
        &mut written.trill,
        &mut written.small_note,
        &mut written.mordent,
    ] {
        *odds = Odds {
            from: odds.from.map(hundredth),
            rich: odds.rich.map(hundredth),
            to: odds.to.map(hundredth),
            after_short: hundredth(odds.after_short),
            slow: hundredth(odds.slow),
            closes: hundredth(odds.closes),
        };
    }
    written.in_a_row = hundredth(written.in_a_row);
    written.again = hundredth(written.again);
    // A quarter has half as many as a half.
    let all = |counts: [[f64; 7]; 3]| sums(&counts).iter().sum::<f64>();
    let aim = all(plays(&tunes, &SPARE, &written, 0.5)) / 2.0;
    let (mut low, mut high) = (EVEN, NONE);
    while high - low > 0.02 {
        let price = (low + high) / 2.0;
        written.prices[1].1 = price;
        if all(plays(&tunes, &SPARE, &written, 0.25)) > aim {
            low = price;
        } else {
            high = price;
        }
    }
    written.prices[1].1 = hundredth(high);
    Ok((written, tunes))
}

/// How many of each kind.
fn sums(counts: &[[f64; 7]; 3]) -> [f64; 3] {
    counts.map(|kind| kind.iter().sum())
}

/// The signs in the scores of `whose`, by kind and the way a note is come to.
fn wrote(tunes: &[Plain], whose: &[Composer]) -> [[f64; 7]; 3] {
    let mut counts = [[0.0; 7]; 3];
    for place in tunes.iter().flat_map(|tune| &tune.places) {
        if let Some(kind) = place.written.filter(|_| whose.contains(&place.composer)) {
            counts[kind as usize][place.from] += 1.0;
        }
    }
    counts
}

/// The same of what chiff plays.
fn plays(tunes: &[Plain], whose: &[Composer], written: &Written, amount: f64) -> [[f64; 7]; 3] {
    let tunes = tunes.iter().filter(|tune| whose.contains(&tune.composer));
    tunes.fold([[0.0; 7]; 3], |mut sum, tune| {
        for (sum, more) in sum.iter_mut().zip(played(tune, written, amount)) {
            sum.iter_mut()
                .zip(more)
                .for_each(|(sum, more)| *sum += more);
        }
        sum
    })
}

/// How far the number of each kind chiff plays may be from that written, as a share of it,
/// and one more: what is left after [`ROUNDS`] and the rounding.
const NEAR: f64 = 0.1;

/// Shows what the scores have beside what chiff plays, and whether they agree.
fn compare(written: &Written, tunes: &[Plain]) -> bool {
    let mut near = true;
    for (name, whose, amount) in [
        ("Couperin", &RICH[..], 1.0),
        ("Rameau and Bach", &SPARE[..], 0.5),
    ] {
        let count = tunes.iter().filter(|tune| whose.contains(&tune.composer));
        let count: usize = count.map(|tune| tune.places.len()).sum();
        println!("{name}, {count} notes that stand out; chiff at {amount}");
        println!(
            "  come to from: none, the same, a step up, a step down, a third down, further up, further down"
        );
        let (wrote, plays) = (wrote(tunes, whose), plays(tunes, whose, written, amount));
        for kind in KINDS {
            let row = |counts: &[[f64; 7]; 3]| counts[kind as usize].map(|n| n.round() as u32);
            println!(
                "  {kind:?}: written {:?}, played {:?}",
                row(&wrote),
                row(&plays)
            );
            let (wrote, plays) = (sums(&wrote)[kind as usize], sums(&plays)[kind as usize]);
            println!("    {wrote} and {plays:.0}");
            near &= (plays - wrote).abs() <= NEAR * wrote + 1.0;
        }
    }
    near
}

/// How often a bass has a mordent where it leaps up, and a trill where it steps down.
fn bass(pieces: &[Piece]) -> (f64, f64) {
    let share = |from: usize, sign: Sign| {
        let (mut signs, mut all) = (0, 0);
        for piece in pieces {
            let sung: Vec<_> = piece
                .notes
                .iter()
                .filter(|note| note.key.is_some())
                .collect();
            for pair in sung.windows(2) {
                let key = |i: usize| pair[i].key.map_or(0, i16::from);
                let on_beat = (pair[1].start - piece.upbeat).rem_euclid(piece.beat) == 0;
                let stands_out = on_beat && fit::stands_out(piece, pair[1]);
                if stands_out && way(Some(key(1) - key(0))) == from {
                    all += 1;
                    signs += u32::from(pair[1].sign == Some(sign));
                }
            }
        }
        hundredth(f64::from(signs) / f64::from(all))
    };
    (share(5, Sign::Mordent), share(3, Sign::Trill))
}

fn table(written: &Written, bass: (f64, f64)) -> Result<String> {
    formatted(&format!(
        "//! Generated by `tuning/harpsichord-ornaments` (`emit --refit`), do not edit. Fitted to
//! the signs in harpsichord pieces of F. Couperin, J.-Ph. Rameau and J. S. Bach as typeset
//! for the Mutopia Project, CC BY 2.5 and public domain (see `CREDITS.md`).

use crate::arrange::harpsichord::{{Odds, Written}};

pub(super) const WRITTEN: Written = {written:?};

/// How often a bass has a mordent on a note it leaps up to and a trill on one it steps
/// down to, at an amount of 1.
pub(super) const BASS: (f64, f64) = {bass:?};
"
    ))
}

fn formatted(text: &str) -> Result<String> {
    let failed = |e: std::io::Error| Error::new(format!("rustfmt: {e}"));
    let mut rustfmt = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    if let Some(mut to) = rustfmt.stdin.take() {
        to.write_all(text.as_bytes()).map_err(failed)?;
    }
    let output = rustfmt.wait_with_output().map_err(failed)?;
    if output.status.success() {
        String::from_utf8(output.stdout).map_err(|e| Error::new(e.to_string()))
    } else {
        Err(Error::new("rustfmt failed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ships_what_it_fits() {
        assert!(run(&["check"]).unwrap());
    }

    /// Each piece ends where its bars do, but for what its upbeats before the repeats
    /// take.
    #[test]
    fn reads_whole_bars() {
        let pieces = score::read(include_str!("../melodies.txt")).unwrap();
        assert_eq!(pieces.len(), 19);
        for piece in pieces {
            let last = piece.notes.last().unwrap();
            let end = last.start + last.length;
            let whole = end % piece.bar == 0 || (end + piece.upbeat) % piece.bar == 0;
            assert!(whole, "{}", piece.title);
        }
    }
}
