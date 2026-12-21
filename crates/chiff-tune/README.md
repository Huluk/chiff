# chiff-tune

Tuning chiff's constants to recordings. A workspace crate, never published;
its API is unstable. It reaches chiff's insides through chiff's cargo
feature `tuning`, off by default and outside semver.

## Data

No data lives in the repository. Each corpus has a manifest,
`tuning/data/<corpus>.tsv` (format in `src/manifest.rs`): source, licence,
credit, and every file with its sha256, size, singer and split.

The cache is `data/` at the repository's root (ignored by git), or
`$CHIFF_TUNE_DATA`:

```sh
cargo run -p chiff-tune -- data where
cargo run -p chiff-tune -- data status <corpus>
cargo run -p chiff-tune -- data fetch <corpus>
cargo run -p chiff-tune -- data adopt <corpus> <folder>   # hard links, checked
cargo run -p chiff-tune -- data scan <folder>             # rows for a manifest
```

Downloads use `curl` over https only; from an archive (zip) only the
files the manifest lists are written, by their listed paths, each once.
Every file is checked against its sha256 before a stage reads it. Nothing
downloaded is run.

A manifest's licence is free text, for the record; nothing checks it. A
pull request that adds or changes fitted values names the data they were
fitted on and each dataset's licence.

## Splits and people

These rules guard against accidents (a slip in a manifest, a recipe that
uses the wrong rows), not against a manifest or recipe written to get
around them.

- Fits use train rows and rows without a split. Where a corpus's singers
  are people and it has splits, a manifest row of a person without a
  split is refused, so a test singer's extra file cannot reach a fit.
  Checks may also use the validation rows of the people listed as
  `legacy_check_singers` in the recipe's inputs. Reports use validation
  rows. No stage uses test rows.
- Writing a value (`emit`) is refused for validation and test rows, for
  fewer than 3 people where a corpus's singers are people (`speakers
  yes`; corpora of instruments alone are exempt), and where the recipe's
  credits file (`CREDITS.md`) does not link a corpus's source exactly.
- Fits per person stay in the cache's `private/`; `PerPerson::aggregate`
  makes a group value of them from at least 3 people. The types guard
  against a slip only: a recipe can still take one person's value out
  through the public accessors and write it with the group's provenance.

## Measuring

`measure` is Tontreffer's `tool/voice_fit/extract.dart`, ported in its
units and windows: WAV in (mono, halved towards 22.05 kHz), the McLeod
pitch track, harmonic levels and the noise between them, held notes and
their vibrato and attack (WAV only; the Dart also read AIFF, NSP and
ffmpeg input). Its tests run on synthetic signals and chiff's renders;
those on recordings are ignored by default, need VocalSet in the cache
(`tuning/data/vocalset.tsv`) and fail where it is not there:

```sh
cargo test -p chiff-tune --release -- --ignored
```

Deviations from the Dart: notes are measured at the rate the audio was
halved to, where the Dart assumed 22050 Hz. It read 48 kHz files (CSD)
147 cents flat and their times 1.088 times too late; tables of 44.1 kHz
corpora (VocalSet, Cantoría) are comparable.

## Recipes

One small binary per instrument under `tuning/<instrument>/` (the voice's:
`tuning/voice/`) implements
`recipe::Recipe` and calls `recipe::main`. Its stages:

```sh
cargo run -p tune-<x> --release -- fetch | measure | fit | emit --refit | check | report
```

`measure` keeps its results in the cache (`measured/<recipe>/`): as JSON
for the stages after it and, where the recipe gives columns, as a table
(`measured.tsv`, one line per measured item, after its corpus, path,
singer and split).

Its choices (limits, adjustments by ear, fixed values, tolerances, data) are
in `tuning/<x>/inputs.toml`, each with who set it and when.

## Known limits

- A vibrato's depth reads about 0.62 of its true size at 5.5 Hz: the
  pitch track's 93 ms frame averages the swing (`sin x / x`). Depths
  are comparable between recordings and chiff's renders, not with a
  depth asked for.
- chiff's voice reads 11 cents sharp under a 50-cent vibrato (its
  median pitch over the note), to be checked in the voice recipe.

- Files are checked by path, then opened again by path to be used
  (hashed, hard-linked, measured): a process changing the cache in
  between is not noticed. The cache is one person's or one machine's;
  run one command on a corpus at a time.
