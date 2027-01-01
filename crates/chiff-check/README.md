# chiff-check

Compares chiff's sounds: this version with another, and one platform with
the next. A tool of this repository, never published. No reference sounds
are kept: both sides are rendered when they are compared.

The sounds (`src/cases.rs`) are notes of every instrument across its
compass, and its ways of playing: chords, melodies, slurs, releases, hits, flute
kinds, organ stops, vowels, voices, other sample rates, notes of 20 s. Not
among them: timelines, which the tests cover, and [whole tunes](#does-a-tune-come-out-even).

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
90, 180 and 500 ms apart, low to high, in each way a track plays two notes.
It compares the two with the first note held on and with the second alone:

- how far the sound falls between them, and for how long;
- whether the second note is as strong as alone;
- whether it clicks.

What is allowed differs by instrument: a harp's string rings into its next
pluck, an organ's pipe closes well before. Each limit stands with its reason and
what was measured. The hole known between a guitar's strums is held to what
it is, so that it doesn't grow. A new instrument fails the test until
it is struck too. A string's swing going on where the cello's bow turns is
checked by the cello's own tests.

## Does a tune come out even?

```sh
cargo run --release -p chiff-check -- tunes      # all 91 tunes: about a minute
cargo run --release -p chiff-check -- tunes 20   # the first 20, as the tests
```

plays tunes with ornaments and an expression of 0.5, on guitars also fingerstyle, and lists
the notes that stick out by 1 dB or more, with tune, time and key (`src/tunes.rs`):

- softer or louder than both notes around it, where no rest is;
- the same where one of the three has an ornament;
- weak in its first 14 ms against the rest of it.

Each note is compared with the same note alone and without expression. The tunes are
Greensleeves and the 90 folk tunes of the Public Domain Song Anthology (CC0) in
[`tuning/chords`](../../tuning/chords/README.md#data).

`cargo test -p chiff-check` holds guitars, harp, harpsichord and piano to limits over the
first 20 tunes, each limit beside what was measured. Flute, clarinet and voice are listed but not
held to any: they shape a note by those around it, so the note alone is a poor
measure. On them, and on the piano, a note lower than both its neighbours may be softer and a
higher one louder, as the expression means it.

Not heard: notes inside an ornament but its longest, the organ, and the cello, which shapes its
phrases with the bow.

Run on the versions before three faults were mended that had been found by ear, it
lists them:

| Fault | Listed as |
|---|---|
| A guitar's ornaments ended on a weak slur | 13.6 dB softer, by an ornament |
| A string let go too early cancelled the next note's start | weak start by 1.9 dB |
| A note of Greensleeves fell with a part of a phrase cut too short | 1.1 dB softer, fingerstyle |

The last lies within the limits of the tests, as other notes still fall by up to 1.9 dB where a
part of a phrase ends: only the list shows it.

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
