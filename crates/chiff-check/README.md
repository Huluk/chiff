# chiff-check

Compares chiff's sounds: this version with another, and one platform with
the next. A tool of this repository, never published. No reference sounds
are kept: both sides are rendered when they are compared.

The sounds (`src/cases.rs`) are notes of every instrument across its
compass, and its ways of playing: chords, runs, releases, hits, flute
kinds, organ stops, vowels, voices, other sample rates, notes of 20 s. Not
among them: plans and timelines, which the tests cover.

## Did a sound change?

```sh
crates/chiff-check/against.sh            # against origin/main
crates/chiff-check/against.sh REVISION   # against any other
```

renders the sounds of that revision and of this checkout on this machine
and lists those that changed, with the largest difference between two
samples. It fails if a sound differs in any bit while its instrument's
`revision` did not rise. A change that is meant raises it, as callers
key the sounds they keep by it.

Each side renders the cases of its own checkout and those of the same name
are compared, so a case that is to sound otherwise gets another name.
Cases in one version only are listed, and don't fail the check: read that
list when a pull request removes any. A revision older than this crate is
rendered by this checkout's, as long as the interface it uses is the same.

## Do platforms agree?

```sh
cargo run --release -p chiff-check -- render FOLDER          # on each
cargo run --release -p chiff-check -- platforms FOLDER FOLDER...
```

compares every pair: each sample within 2^-20 (−120 dBFS), what chiff
promises across targets
([seeds and determinism](../../doc/concepts.md#seeds-and-determinism)).

WebAssembly is one of the platforms. Node renders there:

```sh
rustup target add wasm32-wasip1
cargo build --release -p chiff-check --target wasm32-wasip1
node crates/chiff-check/wasm.mjs target/wasm32-wasip1/release/chiff-check.wasm FOLDER
```

## Is every sound sound?

`cargo test -p chiff-check` listens to each sound by itself, whatever it
sounded like before: no click, gap, sudden end, silence or peak above
−1 dBFS (`src/faults.rs`). Pitch, loudness and evenness, note by note, are
for [`chiff-tune verify`](../chiff-tune/README.md#verify).

## Does a repeated note break?

The same `cargo test` strikes a key twice on every instrument (`src/repeats.rs`):
90, 180 and 500 ms apart, low to high, in each way a track plays two notes, and
in a run. It compares the two with the first note held on and with the second alone:

- how far the sound falls between them, and for how long;
- whether the second note is as strong as alone;
- whether it clicks.

What is allowed differs by instrument: a harp's string rings into its next
pluck, an organ's pipe closes well before. Each limit stands with its reason and
what was measured. The holes known on the guitar and the piano are held to what
they are, so that they don't grow. A new instrument fails the test until
it is struck too. A string's swing going on where the cello's bow turns is
checked by the cello's own tests.

## What does the interface look like?

[`doc/interface/`](../../doc/interface) lists every public type, function
and constant of `chiff`, without documentation or bodies, a file for each
public module. `cargo test -p chiff-check` fails where one is not what the
source says
(`tests/interface.rs`); after a change to the interface, write them anew:

```sh
CHIFF_WRITE_INTERFACE=1 cargo test -p chiff-check --test interface
```

## On GitHub

Both comparisons run on GitHub for every pull request (`.github/workflows/checks.yml`),
the platforms being Linux on x64 and arm64, Windows on x64 and WebAssembly, and macOS on
arm64 [on request](../../doc/dev/testing.md#checks); each run's summary shows
the tables.
