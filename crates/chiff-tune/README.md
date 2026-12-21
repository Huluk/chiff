# chiff-tune

Tuning chiff's constants to recordings. A workspace crate, never published;
its API is unstable. It reaches chiff's insides through chiff's cargo
feature `tuning`, off by default and outside semver.

## Data

No data lives in the repository. Each corpus has a manifest,
`tuning/data/<corpus>.tsv` (format in `src/manifest.rs`): source, licence,
category, credit, and every file with its sha256, size, singer and split.

The cache is `data/` at the repository's root (ignored by git), or
`$CHIFF_TUNE_DATA`:

```sh
cargo run -p chiff-tune -- data where
cargo run -p chiff-tune -- data status <corpus>
cargo run -p chiff-tune -- data fetch <corpus>
cargo run -p chiff-tune -- data adopt <corpus> <folder>   # hard links, checked
cargo run -p chiff-tune -- data scan <folder>             # rows for a manifest
```

Downloads use `curl` over https only; from an archive (zip) only the files
the manifest lists are written, by their listed paths. Every file is checked
against its sha256 before a stage reads it. Nothing downloaded is run.

## The licence gate

The gate guards against accidents (a slip in a manifest, a recipe that
uses the wrong rows), not against a manifest or recipe written to get
around it: the manifest's licence and category, and the recipe's code,
are trusted to be honest.

- Categories: `permissive` (CC0, public domain, MIT, CC BY),
  `share-alike` (CC BY-SA), `owner-accepted` (with the decision's date
  and a one-line quote of the terms), `non-commercial`. A manifest whose
  category contradicts its licence (NC, SA, also spelled out) is refused,
  ND is refused, and so are copyleft licences (GPL, MPL, GFDL, ODbL, …).
- Fits use train rows and rows without a split, only of corpora whose
  licence the recipe's target admits. Checks may also use the people listed as
  `legacy_check_singers` in the recipe's inputs. Reports use validation
  rows.
- Writing a value (`emit`) is refused for licences the target does not
  admit (share-alike only into a share-alike data package, non-commercial
  nowhere), for test rows, for fewer than 3 people, and where the target's
  `CREDITS.md` does not link a corpus's source exactly.
- Fits per person stay in the cache's `private/`; `PerPerson::aggregate`
  makes a group value of them from at least 3 people. The types guard
  against a slip only: a recipe can still take one person's value out
  through the public accessors and write it with the group's provenance.

## Recipes

One small binary per instrument under `tuning/<instrument>/` implements
`recipe::Recipe` and calls `recipe::main`. Its stages:

```sh
cargo run -p tune-<x> --release -- fetch | measure | fit | emit --refit | check | report
```

Its choices (limits, adjustments by ear, fixed values, tolerances, data) are
in `tuning/<x>/inputs.toml`, each with who set it and when.

## Known limits

- Files are checked by path, then opened again by path to be used
  (hashed, hard-linked, measured): a process changing the cache in
  between is not noticed. The cache is one person's or one machine's;
  run one command on a corpus at a time.
