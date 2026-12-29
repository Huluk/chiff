//! A recipe: how one instrument's constants are tuned to recordings, run in
//! stages from a small binary per instrument (`tuning/<instrument>/`):
//!
//! - `fetch`: the corpora the recipe uses into the cache;
//! - `measure`: each file to what the recipe measures on it, kept in the
//!   cache (`measured/<recipe>/measured.json`) for the stages below, and
//!   as a table for a person or a script (`measured.tsv`) where the
//!   recipe gives its columns;
//! - `fit`: the tunable fields fitted to training rows, shown against the
//!   shipped values and kept as `fit.tsv`;
//! - `emit --refit`: the fit written into the repository with a header
//!   naming its data, a deliberate step; refused where the gate refuses
//!   (see [`crate::provenance`]) or the credits do not link a source;
//! - `check`: fit again, the legacy check singers' validation rows
//!   included, and compare field by field with the shipped values within
//!   the inputs' tolerances; exits 1 outside;
//! - `report`: Markdown in the cache (`report.md`): the recipe's errors
//!   on validation rows, then the data behind them.

use crate::cache::{self, Cache};
use crate::inputs::Inputs;
use crate::manifest::{Manifest, Row};
use crate::provenance::{self, Fitted, Measured, PerPerson, Provenance, Purpose, Selection};
use crate::{Result, Workspace, fail, io_at};
use chiff::InstrumentKind;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// A table of tuned values as named numbers, for comparing and keeping.
pub trait Fields {
    /// Each field's name (`.`-separated groups, as tolerances use them)
    /// and value.
    fn fields(&self) -> Vec<(String, f64)>;
}

/// One instrument's recipe; its files are measured on several threads.
pub trait Recipe: Sync {
    /// Its name: its folder in `tuning/` and in the cache.
    const NAME: &'static str;
    /// The instrument tuned, for its `revision` in the generated header; none
    /// for a recipe of something else.
    const INSTRUMENT: Option<InstrumentKind>;
    /// The credits file of the values written, from the repository's root.
    const CREDITS: &'static str;
    /// The generated file, from the repository's root.
    const OUTPUT: &'static str;
    /// What is measured on one file.
    type Measured: Serialize + DeserializeOwned + Send;
    /// The tunable fields.
    type Tuned: Fields;

    /// The corpora it uses, by manifest name.
    fn corpora(&self) -> Vec<&'static str>;

    /// Whether it needs `row` of `corpus` for a measurement; a file it does
    /// not need may be missing.
    fn needs(&self, _corpus: &str, _row: &Row) -> bool {
        true
    }

    /// Measures `row`'s file at `file` (checked); `None` where the
    /// recipe does not measure such a file (a score, say).
    fn measure(
        &self,
        file: &Path,
        row: &Row,
        corpus: &Corpus<'_>,
    ) -> Result<Option<Self::Measured>>;

    /// The columns of the measure stage's table after `corpus path singer
    /// split`; none for no table.
    fn columns(&self) -> Vec<String> {
        Vec::new()
    }

    /// The table's lines of `row`'s measurement, each its cells; a line
    /// shorter than [`Self::columns`] is padded with empty cells.
    fn lines(&self, _value: &Self::Measured, _row: &Row) -> Vec<Vec<String>> {
        Vec::new()
    }

    /// What the measure stage's line of a corpus adds after its count of
    /// files, from the corpus's measurements; nothing by default.
    fn summary(&self, _measured: &[&Self::Measured]) -> String {
        String::new()
    }

    /// Fits the tunable fields to `data`; the value is to come from
    /// `data.fitted` or a [`PerPerson::aggregate`].
    fn fit(
        &self,
        data: &Selection<'_, Self::Measured>,
        cx: &Context<'_>,
    ) -> Result<Fitted<Self::Tuned>>;

    /// The values chiff ships, through `chiff::tuning`.
    fn shipped(&self) -> Self::Tuned;

    /// The generated file's text below its header.
    fn emit(&self, tuned: &Self::Tuned) -> String;

    /// The report's Markdown on `fit`'s errors on `validation`.
    fn report(
        &self,
        fit: &Fitted<Self::Tuned>,
        validation: &Selection<'_, Self::Measured>,
    ) -> Result<String>;
}

/// The corpus of a file being measured, for reading its other files.
pub struct Corpus<'a> {
    /// Its manifest.
    pub manifest: &'a Manifest,
    cache: &'a Cache,
}

impl Corpus<'_> {
    /// The checked copy of the corpus's file `path`.
    pub fn file(&self, path: &str) -> Result<PathBuf> {
        let Some(row) = self.manifest.row(path) else {
            return fail(format!(
                "{path}: not in the manifest of {}",
                self.manifest.corpus
            ));
        };
        cache::verify(self.cache, self.manifest, [row])?;
        Ok(self.cache.file(&self.manifest.corpus, row))
    }
}

/// What a fit may use besides its data.
pub struct Context<'a> {
    recipe: &'static str,
    cache: &'a Cache,
    /// The recipe's inputs.
    pub inputs: &'a Inputs,
}

impl Context<'_> {
    /// Keeps fits per person in the cache's `private/<recipe>/<name>.tsv`,
    /// the only place they are written.
    pub fn keep_private<T: Fields>(
        &self,
        name: &str,
        fits: &PerPerson<Fitted<T>>,
    ) -> Result<PathBuf> {
        crate::manifest::check_path(name)?;
        let path = self.cache.private(self.recipe).join(format!("{name}.tsv"));
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(io_at(dir))?;
        }
        let mut text = String::from("person\tfield\tvalue\n");
        for (person, fit) in fits.iter() {
            for (field, value) in fit.value().fields() {
                let _ = writeln!(text, "{person}\t{field}\t{value}");
            }
        }
        fs::write(&path, text).map_err(io_at(&path))?;
        Ok(path)
    }
}

/// A stage to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The corpora into the cache.
    Fetch,
    /// Files to measurements.
    Measure,
    /// The fit, shown.
    Fit,
    /// The fit, written; only with `refit`.
    Emit {
        /// `--refit` given.
        refit: bool,
    },
    /// Fit again and compare with the shipped values.
    Check,
    /// The report.
    Report,
}

impl Stage {
    /// The stage named by command-line arguments.
    pub fn parse(args: &[String]) -> Result<Self> {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        Ok(match args[..] {
            ["fetch"] => Stage::Fetch,
            ["measure"] => Stage::Measure,
            ["fit"] => Stage::Fit,
            ["emit"] => Stage::Emit { refit: false },
            ["emit", "--refit"] => Stage::Emit { refit: true },
            ["check"] => Stage::Check,
            ["report"] => Stage::Report,
            _ => return fail(format!("unknown stage {:?}", args.join(" "))),
        })
    }
}

/// What a stage did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// For a person.
    pub text: String,
    /// False where a check found a field outside its tolerance.
    pub passed: bool,
}

/// Runs `stage` of `recipe` from the command line's arguments; exit code
/// 1 for a failed check, 2 for an error.
pub fn main<R: Recipe>(recipe: R) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stage = match Stage::parse(&args) {
        Ok(stage) => stage,
        Err(e) => {
            eprintln!(
                "{e}\nusage: {} fetch | measure | fit | emit --refit | check | report",
                R::NAME
            );
            return ExitCode::from(2);
        }
    };
    match run(&recipe, &Workspace::here(), stage) {
        Ok(outcome) => {
            println!("{}", outcome.text);
            if outcome.passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

/// What the measure stage kept of `recipe`'s files, for a fit of its own next
/// to the stages; [`provenance::select`] gives the rows it may use.
pub fn measured<R: Recipe>(recipe: &R, ws: &Workspace) -> Result<Vec<Measured<R::Measured>>> {
    load_measured(&ws.cache, R::NAME, &manifests(ws, recipe.corpora())?)
}

/// Runs `stage` of `recipe` in `ws`.
pub fn run<R: Recipe>(recipe: &R, ws: &Workspace, stage: Stage) -> Result<Outcome> {
    let manifests = manifests(ws, recipe.corpora())?;
    let passed = |text: String| Ok(Outcome { text, passed: true });
    match stage {
        Stage::Fetch => {
            let mut text = String::new();
            for m in &manifests {
                let status = crate::fetch::fetch(&ws.cache, m)?;
                let _ = writeln!(text, "{}: {}", m.corpus, status.summary());
            }
            passed(text)
        }
        Stage::Measure => passed(measure(recipe, ws, &manifests)?),
        Stage::Emit { refit: false } => {
            fail("emit writes over the shipped values: only a deliberate refit, with --refit")
        }
        Stage::Fit | Stage::Emit { refit: true } | Stage::Check | Stage::Report => {
            let inputs = Inputs::load(&ws.root.join("tuning").join(R::NAME).join("inputs.toml"))?;
            let cx = Context {
                recipe: R::NAME,
                cache: &ws.cache,
                inputs: &inputs,
            };
            let all = load_measured::<R::Measured>(&ws.cache, R::NAME, &manifests)?;
            let none = BTreeSet::new();
            let fitted = if stage == Stage::Check {
                let legacy = inputs.legacy_check_singers()?;
                recipe.fit(&provenance::select(&all, Purpose::Check, &legacy)?, &cx)?
            } else {
                recipe.fit(&provenance::select(&all, Purpose::Fit, &none)?, &cx)?
            };
            match stage {
                Stage::Fit => {
                    let (table, _) = compare(&recipe.shipped(), fitted.value(), None)?;
                    let path = ws.cache.measured(R::NAME).join("fit.tsv");
                    let mut tsv = String::from("field\tvalue\n");
                    for (field, value) in fitted.value().fields() {
                        let _ = writeln!(tsv, "{field}\t{value}");
                    }
                    fs::write(&path, tsv).map_err(io_at(&path))?;
                    passed(table)
                }
                Stage::Check => {
                    let (text, ok) = compare(&recipe.shipped(), fitted.value(), Some(&inputs))?;
                    Ok(Outcome { text, passed: ok })
                }
                Stage::Report => {
                    let validation = provenance::select(&all, Purpose::Report, &none)?;
                    let mut text = recipe.report(&fitted, &validation)?;
                    text += "\n## Data\n\nFit:\n\n";
                    text += &data_lines(fitted.provenance());
                    text += "\nValidation:\n\n";
                    text += &data_lines(&validation.provenance());
                    let path = ws.cache.measured(R::NAME).join("report.md");
                    fs::write(&path, text).map_err(io_at(&path))?;
                    passed(format!("report: {}", path.display()))
                }
                _ => passed(emit(recipe, ws, &inputs, &fitted)?),
            }
        }
    }
}

fn manifests(ws: &Workspace, corpora: Vec<&str>) -> Result<Vec<Arc<Manifest>>> {
    let mut names = BTreeSet::new();
    let mut manifests = Vec::new();
    for c in corpora {
        let m = ws.manifest(c)?;
        if !names.insert(m.corpus.clone()) {
            return fail(format!("corpus {} listed twice", m.corpus));
        }
        manifests.push(Arc::new(m));
    }
    Ok(manifests)
}

#[derive(Serialize, Deserialize)]
struct Stored<M> {
    key: String,
    rows: Vec<StoredRow<M>>,
}

#[derive(Serialize, Deserialize)]
struct StoredRow<M> {
    corpus: String,
    path: String,
    value: M,
}

/// Names the rows of `manifests` and what a recipe may read of them;
/// measurements are stale when it changes.
fn key(manifests: &[Arc<Manifest>]) -> String {
    let mut text = String::new();
    for m in manifests {
        for row in &m.rows {
            let _ = writeln!(
                text,
                "{}\t{}\t{}\t{}\t{:?}\t{}\t{:?}",
                m.corpus, row.path, row.sha256, row.bytes, row.singer, row.split, row.note
            );
        }
        let _ = writeln!(text, "{}\t{}\t{}", m.corpus, m.licence, m.speakers);
    }
    cache::sha256_bytes(text.as_bytes())
}

fn measure<R: Recipe>(recipe: &R, ws: &Workspace, manifests: &[Arc<Manifest>]) -> Result<String> {
    let mut stored = Stored {
        key: key(manifests),
        rows: Vec::new(),
    };
    let columns = recipe.columns();
    let mut table = format!("corpus\tpath\tsinger\tsplit\t{}\n", columns.join("\t"));
    let mut text = String::new();
    for m in manifests {
        let corpus = Corpus {
            manifest: m,
            cache: &ws.cache,
        };
        let before = stored.rows.len();
        let measured = each(&m.rows, |row| {
            if !recipe.needs(&m.corpus, row) {
                return Ok(None);
            }
            cache::verify(&ws.cache, m, [row])?;
            let file = ws.cache.file(&m.corpus, row);
            recipe.measure(&file, row, &corpus)
        });
        for (row, value) in m.rows.iter().zip(measured) {
            if let Some(value) = value? {
                for mut line in recipe.lines(&value, row) {
                    if line.len() > columns.len() {
                        return fail(format!(
                            "{}: a line of {} cells for {} columns",
                            row.path,
                            line.len(),
                            columns.len()
                        ));
                    }
                    line.resize(columns.len(), String::new());
                    let singer = row.singer.as_deref().unwrap_or("-").to_string();
                    let mut cells = vec![m.corpus.clone(), row.path.clone(), singer];
                    cells.push(row.split.to_string());
                    cells.extend(line);
                    if cells.iter().any(|c| c.contains(['\t', '\n', '\r'])) {
                        return fail(format!("{}: a cell with a tab or line break", row.path));
                    }
                    table += &cells.join("\t");
                    table.push('\n');
                }
                stored.rows.push(StoredRow {
                    corpus: m.corpus.clone(),
                    path: row.path.clone(),
                    value,
                });
            }
        }
        let values: Vec<_> = stored.rows[before..].iter().map(|r| &r.value).collect();
        let summary = recipe.summary(&values);
        let _ = writeln!(
            text,
            "{}: {} of {} files measured{}{summary}",
            m.corpus,
            values.len(),
            m.rows.len(),
            if summary.is_empty() { "" } else { ", " }
        );
    }
    let dir = ws.cache.measured(R::NAME);
    fs::create_dir_all(&dir).map_err(io_at(&dir))?;
    let path = dir.join("measured.json");
    let json = serde_json::to_vec(&stored).map_err(|e| crate::Error::new(e.to_string()))?;
    fs::write(&path, json).map_err(io_at(&path))?;
    if !columns.is_empty() {
        let path = dir.join("measured.tsv");
        fs::write(&path, table).map_err(io_at(&path))?;
    }
    Ok(text)
}

/// `f` of each of `items`, in their order, on `$CHIFF_TUNE_THREADS`
/// threads or else as many as the machine runs at once. After an error no item is started: the results
/// then stop short, and an error is among them.
fn each<T: Sync, U: Send, E: Send>(
    items: &[T],
    f: impl Fn(&T) -> std::result::Result<U, E> + Sync,
) -> Vec<std::result::Result<U, E>> {
    let most = std::env::var("CHIFF_TUNE_THREADS").ok();
    let workers = most
        .and_then(|n| n.parse().ok())
        .filter(|&n: &usize| n > 0)
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()));
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let mut done: Vec<_> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..workers.min(items.len()))
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    while !failed.load(Ordering::Relaxed) {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else {
                            break;
                        };
                        let result = f(item);
                        if result.is_err() {
                            failed.store(true, Ordering::Relaxed);
                        }
                        mine.push((i, result));
                    }
                    mine
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, u)| u).collect()
}

fn load_measured<M: DeserializeOwned>(
    cache: &Cache,
    recipe: &str,
    manifests: &[Arc<Manifest>],
) -> Result<Vec<Measured<M>>> {
    let path = cache.measured(recipe).join("measured.json");
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return fail("nothing measured yet: run measure");
        }
        Err(e) => return Err(io_at(&path)(e)),
    };
    let stored: Stored<M> = serde_json::from_slice(&bytes)
        .map_err(|e| crate::Error::new(format!("{}: {e}", path.display())))?;
    if stored.key != key(manifests) {
        return fail("the manifests changed since measure: run measure again");
    }
    let rows: BTreeMap<(&str, &str), (&Arc<Manifest>, &Row)> = manifests
        .iter()
        .flat_map(|m| {
            m.rows
                .iter()
                .map(move |row| ((m.corpus.as_str(), row.path.as_str()), (m, row)))
        })
        .collect();
    stored
        .rows
        .into_iter()
        .map(|r| match rows.get(&(r.corpus.as_str(), r.path.as_str())) {
            Some((m, row)) => Ok(Measured::new(r.value, (*row).clone(), Arc::clone(m))),
            None => fail(format!("{}/{}: measured but not listed", r.corpus, r.path)),
        })
        .collect()
}

/// The table of shipped against fitted values; with `inputs`, each
/// field's tolerance and whether all hold.
fn compare<T: Fields>(shipped: &T, fitted: &T, inputs: Option<&Inputs>) -> Result<(String, bool)> {
    let shipped = shipped.fields();
    let fitted_fields = fitted.fields();
    let fitted: BTreeMap<String, f64> = fitted_fields.iter().cloned().collect();
    let named: BTreeSet<&String> = shipped.iter().map(|(k, _)| k).collect();
    if named.len() != shipped.len() || fitted.len() != fitted_fields.len() {
        return fail("a field named twice");
    }
    if shipped.len() != fitted.len() || shipped.iter().any(|(k, _)| !fitted.contains_key(k)) {
        return fail("the fit and the shipped values have different fields");
    }
    let mut text = String::from("| field | shipped | fit | difference |");
    text += if inputs.is_some() {
        " tolerance | |\n|---|---|---|---|---|---|\n"
    } else {
        "\n|---|---|---|---|\n"
    };
    let mut all = true;
    for (field, s) in &shipped {
        let f = fitted[field];
        let _ = write!(text, "| {field} | {s} | {f} | {:+} |", f - s);
        if let Some(inputs) = inputs {
            let tolerance = inputs.tolerance(field)?;
            let holds = tolerance.holds(*s, f);
            all &= holds;
            let _ = write!(
                text,
                " {tolerance:?} | {} |",
                if holds { "ok" } else { "OUTSIDE" }
            );
        }
        text.push('\n');
    }
    Ok((text, all))
}

fn data_lines(p: &Provenance) -> String {
    let mut text = String::new();
    for (name, used) in p.corpora() {
        let splits: Vec<String> = used.splits.iter().map(|s| s.to_string()).collect();
        let _ = writeln!(
            text,
            "- {name}: {} ({}); {} rows, {} people, splits {}; {}",
            used.title,
            used.licence,
            used.rows.len(),
            used.people.len(),
            splits.join(" "),
            used.credit
        );
    }
    text
}

fn emit<R: Recipe>(
    recipe: &R,
    ws: &Workspace,
    inputs: &Inputs,
    fitted: &Fitted<R::Tuned>,
) -> Result<String> {
    fitted.provenance().admit()?;
    let credits_path = ws.root.join(R::CREDITS);
    let credits = fs::read_to_string(&credits_path).map_err(io_at(&credits_path))?;
    let mut data = Vec::new();
    for (name, used) in fitted.provenance().corpora() {
        if !credited(&credits, &used.source) {
            return fail(format!(
                "{}: no credit for {name} (its source {})",
                credits_path.display(),
                used.source
            ));
        }
        data.push(format!(
            "{} ({}, {})",
            used.credit, used.licence, used.source
        ));
    }
    let mut text = format!(
        "// @generated by tuning/{} (emit --refit). Do not edit.\n",
        R::NAME
    );
    let _ = writeln!(
        text,
        "// Values: refit {}.",
        command_output("date", &["+%F"])
    );
    for line in data {
        let _ = writeln!(text, "// Data: {line}.");
    }
    let revision =
        R::INSTRUMENT.map(|kind| format!(", revision({kind:?}) {}", chiff::revision(kind)));
    let _ = writeln!(
        text,
        "// Inputs: tuning/{}/inputs.toml sha256 {}; chiff {}{}.",
        R::NAME,
        inputs.sha256(),
        command_output(
            "git",
            &[
                "-C",
                &ws.root.to_string_lossy(),
                "rev-parse",
                "--short",
                "HEAD"
            ]
        ),
        revision.unwrap_or_default()
    );
    text += "\n";
    text += &recipe.emit(fitted.value());
    let path = ws.root.join(R::OUTPUT);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_at(parent))?;
    }
    fs::write(&path, text).map_err(io_at(&path))?;
    Ok(format!("wrote {}", path.display()))
}

/// Whether `credits` names `source` as a whole link, not a part of one.
fn credited(credits: &str, source: &str) -> bool {
    credits.match_indices("https://").any(|(at, _)| {
        let link = credits[at..]
            .split(|c: char| c.is_whitespace() || "<>()[]\"'".contains(c))
            .next()
            .unwrap_or_default();
        link.trim_end_matches(['.', ',', ';', ':']) == source
    })
}

fn command_output(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::tests::{manifest_text, scratch};
    use crate::provenance::tests::measured;

    struct Toy {
        shipped: f64,
    }

    struct Level(f64);

    impl Fields for Level {
        fn fields(&self) -> Vec<(String, f64)> {
            vec![("level".to_string(), self.0)]
        }
    }

    impl Recipe for Toy {
        const NAME: &'static str = "toy";
        const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::PlainTone);
        const CREDITS: &'static str = "CREDITS.md";
        const OUTPUT: &'static str = "out/tuned.rs";
        type Measured = f64;
        type Tuned = Level;

        fn corpora(&self) -> Vec<&'static str> {
            vec!["toy"]
        }

        fn needs(&self, _: &str, row: &Row) -> bool {
            row.path != "spare.txt"
        }

        fn measure(&self, file: &Path, _: &Row, _: &Corpus<'_>) -> Result<Option<f64>> {
            Ok(fs::read_to_string(file)?.parse().ok())
        }

        fn columns(&self) -> Vec<String> {
            vec!["level".to_string(), "note".to_string()]
        }

        fn lines(&self, value: &f64, _: &Row) -> Vec<Vec<String>> {
            vec![vec![value.to_string()]]
        }

        fn summary(&self, measured: &[&f64]) -> String {
            format!("sum {}", measured.iter().copied().sum::<f64>())
        }

        fn fit(&self, data: &Selection<'_, f64>, _: &Context<'_>) -> Result<Fitted<Level>> {
            let values: Vec<f64> = data.items().iter().map(|m| m.value).collect();
            Ok(data.fitted(Level(values.iter().sum::<f64>() / values.len() as f64)))
        }

        fn shipped(&self) -> Level {
            Level(self.shipped)
        }

        fn emit(&self, tuned: &Level) -> String {
            format!("pub const LEVEL: f64 = {:?};\n", tuned.0)
        }

        fn report(&self, fit: &Fitted<Level>, validation: &Selection<'_, f64>) -> Result<String> {
            Ok(format!(
                "level {}, {} validation rows\n",
                fit.value().0,
                validation.items().len()
            ))
        }
    }

    #[test]
    fn stages_from_measure_to_emit() {
        let root = scratch("stages");
        let files: [(&str, &[u8], &str, &str); 6] = [
            ("s1.txt", b"1", "s1", "train"),
            ("s2.txt", b"2", "s2", "train"),
            ("s3.txt", b"3", "s3", "train"),
            ("s4.txt", b"10", "s4", "validation"),
            ("score.mid", b"MThd", "-", "-"),
            ("spare.txt", b"5", "s5", "train"),
        ];
        fs::create_dir_all(root.join("copy")).unwrap();
        for (path, bytes, _, _) in &files {
            fs::write(root.join("copy").join(path), bytes).unwrap();
        }
        fs::create_dir_all(root.join("tuning/data")).unwrap();
        fs::write(root.join("tuning/data/toy.tsv"), manifest_text(&files)).unwrap();
        fs::create_dir_all(root.join("tuning/toy")).unwrap();
        let entry = "by = \"owner\"\ndate = \"2026-12-21\"\n";
        let inputs = format!(
            "[tolerance.level]\nvalue = 0.1\n{entry}[data.legacy_check_singers]\nvalue = [\"toy/s4\"]\n{entry}"
        );
        fs::write(root.join("tuning/toy/inputs.toml"), inputs).unwrap();
        let ws = Workspace {
            cache: Cache::new(root.join("data")),
            root: root.clone(),
        };
        let m = ws.manifest("toy").unwrap();
        assert!(
            cache::adopt(&ws.cache, &m, &root.join("copy"))
                .unwrap()
                .complete()
        );

        fs::remove_file(ws.cache.raw("toy").join("spare.txt")).unwrap();

        let toy = Toy { shipped: 4.0 };
        assert!(run(&toy, &ws, Stage::Fit).is_err(), "nothing measured");
        assert!(
            run(&toy, &ws, Stage::Measure)
                .unwrap()
                .text
                .contains("toy: 4 of 6 files measured, sum 16\n")
        );
        let table = fs::read_to_string(ws.cache.measured("toy").join("measured.tsv")).unwrap();
        assert!(table.starts_with("corpus\tpath\tsinger\tsplit\tlevel\tnote\n"));
        assert!(
            table.contains("\ntoy\ts4.txt\ts4\tvalidation\t10\t\n"),
            "{table}"
        );
        assert!(
            run(&toy, &ws, Stage::Fit)
                .unwrap()
                .text
                .contains("| level | 4 | 2 | -2 |")
        );
        assert!(
            run(&toy, &ws, Stage::Check).unwrap().passed,
            "legacy rows in the check"
        );
        assert!(
            !run(&Toy { shipped: 2.0 }, &ws, Stage::Check)
                .unwrap()
                .passed
        );
        assert!(run(&toy, &ws, Stage::Report).is_ok());

        assert!(run(&toy, &ws, Stage::Emit { refit: false }).is_err());
        fs::write(root.join("CREDITS.md"), "Nothing yet.\n").unwrap();
        assert!(
            run(&toy, &ws, Stage::Emit { refit: true }).is_err(),
            "no credit"
        );
        fs::write(
            root.join("CREDITS.md"),
            "Toys, <https://example.org/toys>.\n",
        )
        .unwrap();
        assert!(
            run(&toy, &ws, Stage::Emit { refit: true }).is_err(),
            "another source"
        );
        fs::write(root.join("CREDITS.md"), "Toy, <https://example.org/toy>.\n").unwrap();
        run(&toy, &ws, Stage::Emit { refit: true }).unwrap();
        let out = fs::read_to_string(root.join("out/tuned.rs")).unwrap();
        assert!(out.starts_with("// @generated by tuning/toy"));
        assert!(out.ends_with("pub const LEVEL: f64 = 2.0;\n"));

        assert!(manifests(&ws, vec!["toy", "toy"]).is_err());
        let text = fs::read_to_string(root.join("tuning/data/toy.tsv")).unwrap();
        let noted = text.replace("\ts1\ttrain\t\n", "\ts1\ttrain\tnoted\n");
        assert_ne!(noted, text);
        fs::write(root.join("tuning/data/toy.tsv"), noted).unwrap();
        assert!(
            run(&toy, &ws, Stage::Fit).is_err(),
            "measured before the note"
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn each_stops_after_an_error() {
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
        let names: Vec<String> = (0..8 * workers + 8).map(|i| format!("f{i}")).collect();
        let started = AtomicUsize::new(0);
        let results = each(&names, |name| {
            started.fetch_add(1, Ordering::Relaxed);
            if name == "f3" || name == "f6" {
                return Err(name.clone());
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            Ok(())
        });
        assert_eq!(results.iter().find_map(|r| r.clone().err()).unwrap(), "f3");
        assert_eq!(results.len(), started.load(Ordering::Relaxed));
        assert!(results.len() < names.len());
    }

    struct Table(Vec<(&'static str, f64)>);

    impl Fields for Table {
        fn fields(&self) -> Vec<(String, f64)> {
            self.0.iter().map(|(k, v)| (k.to_string(), *v)).collect()
        }
    }

    #[test]
    fn compare_refuses_a_field_twice() {
        let a = Table(vec![("a", 1.0)]);
        let aa = Table(vec![("a", 1.0), ("a", 1.0)]);
        let ab = Table(vec![("a", 1.0), ("b", 999.0)]);
        assert!(compare(&a, &a, None).is_ok());
        assert!(compare(&aa, &ab, None).is_err());
        assert!(compare(&a, &aa, None).is_err());
    }

    #[test]
    fn emit_and_keep_private_by_the_gate() {
        let root = scratch("gate");
        fs::write(root.join("CREDITS.md"), "Toy, <https://example.org/toy>.\n").unwrap();
        let ws = Workspace {
            cache: Cache::new(root.join("data")),
            root: root.clone(),
        };
        let inputs = Inputs::default();
        let none = BTreeSet::new();
        let rows = [
            ("a", "s1", "train"),
            ("b", "s2", "train"),
            ("c", "s3", "train"),
        ];
        let all = measured(&rows);
        let fit = provenance::select(&all, Purpose::Fit, &none).unwrap();
        let two = provenance::select(&all[..2], Purpose::Fit, &none).unwrap();
        let toy = Toy { shipped: 1.0 };
        assert!(emit(&toy, &ws, &inputs, &two.fitted(Level(1.0))).is_err());
        assert!(emit(&toy, &ws, &inputs, &fit.fitted(Level(1.0))).is_ok());

        let cx = Context {
            recipe: Toy::NAME,
            cache: &ws.cache,
            inputs: &inputs,
        };
        let each = fit
            .by_person()
            .try_map(|_, s| Ok(s.fitted(Level(s.items().len() as f64))))
            .unwrap();
        let path = cx.keep_private("men/vowels", &each).unwrap();
        assert!(
            fs::read_to_string(path)
                .unwrap()
                .contains("toy/s3\tlevel\t1\n")
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
