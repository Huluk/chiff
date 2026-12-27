# Agent instructions

- Licence of this repository: MIT. Dependencies (also transitive):
  MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0, CC0-1.0 only; never
  GPL, LGPL, AGPL, MPL.
- Data fitted to recordings: permissive sources only, each credited in
  `CREDITS.md`. Data derived from CC BY-SA recordings (the Piteå organ)
  goes only into `crates/chiff-organ`, never into `crates/chiff`;
  `chiff` never depends on `chiff-organ`.
- A pull request that adds or changes fitted values names the data they
  were fitted on and each dataset's licence.
- New or changed tunings must be reproducible from the committed files
  alone: the fit is code in the instrument's recipe (`tuning/<instrument>/`),
  its recordings have a manifest in `tuning/data/`, and choices by ear or by
  hand stand in `inputs.toml` with who made them, when and why. No values
  from scripts, notes or measurements kept elsewhere. The recipe's `check`
  passes, each tolerance giving its reason.
- No per-singer parameter set that would rebuild a real singer's voice.
- Sounds need not match Tontreffer's. A change of a model's output raises
  its `revision`; a change that is not meant to alter a sound leaves every
  sample as it was: `crates/chiff-check/against.sh` compares with main
  ([doc/dev/testing.md](doc/dev/testing.md)). Between platforms a sample differs by
  2^-20 at most.
- The library does no I/O, starts no threads and keeps no global state;
  rendering is deterministic for a given seed.
- While working, test and lint only the crates changed (`cargo test -p <crate>`);
  after a change in `chiff` or `chiff-tune`, also those that use it. Run a
  recipe's `measure` only when its recordings or the measuring changed.
- Before a commit, all of it: `crates/chiff-check/against.sh`, `cargo fmt --check`, `cargo clippy --workspace
  --all-targets -- -D warnings` with the default features and again with
  `--all-features`, `cargo clippy -p chiff --all-targets -- -D warnings`
  with and without `--features tuning`, `cargo test --workspace
  --all-features` (the organ of `chiff-c` is a feature) and
  `cargo test -p chiff` (without its features, which the workspace turns on),
  `cargo deny check licenses` (`deny.toml`, the list above) where
  cargo-deny is installed (`cargo install cargo-deny --locked`; not
  required otherwise);
  in `dart/`, `dart format --set-exit-if-changed .`, `dart analyze` and
  `dart test`, and after `js/build.sh organ`
  `dart test -p chrome -c dart2js,dart2wasm`; in `js/`, `./build.sh`, `npm ci` and `npm test`.
- Pull request descriptions start with "What a library user notices":
  what someone calling chiff (Rust or C) meets differently: sound
  (bit-identical or not), interface, error codes, `chiff.h`,
  compatibility; "Nothing" where so. Tontreffer only where it starts
  using the change.
- Documentation has two readers, on separate pages. `doc/`, the READMEs and
  the public rustdoc are for someone using chiff; `doc/dev/` is for someone
  working on it. How something is computed, fitted, checked or was decided, code
  paths, plans, clips and placements, rejected options, history and comparisons
  with Tontreffer go only into `doc/dev/`. User pages do not mention the planner.
  What an instrument is fitted to, how, and how close it comes go into its recipe's
  README (`tuning/<instrument>/`); how its model works, and everything about an
  instrument without a recipe, into `doc/dev/instruments/`.
- Writing: start a page with what the reader can do with it. An example comes
  before the rules. Short sentences, one thought each; lists and tables for what
  is looked up. Each fact has one home, and other pages link to it.
- Tuning data (`chiff-tune`): agents on this machine set
  `CHIFF_TUNE_DATA=$HOME/Documents/chiff/data`, a cache shared
  by all worktrees, so each corpus is downloaded once; without it the
  cache is `data/` in the worktree.
- A tuning task that hands over listening files attaches the comparison
  sheet of its reference against them (`chiff-tune compare`, see
  `crates/chiff-tune/README.md`).
