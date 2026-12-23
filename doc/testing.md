# Testing

How chiff is checked: unit tests per piece, reference sounds per
instrument, and the checks every change passes.

## Checks

Every commit passes:

- `cargo fmt --check`;
- `cargo clippy --workspace --all-targets -- -D warnings`, once with the
  default features and once more with `--all-features`, and
  `cargo clippy -p chiff --all-targets -- -D warnings` with and without
  `--features tuning` (the workspace's `chiff-tune` turns it on);
- `cargo test -p chiff`, without `tuning`;
- `cargo test --workspace --all-features`, in debug and in release
  (`--release`), the organ of `chiff-c` being a feature;
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`;
- `cargo package`, which builds the crate as published;
- the header compiles as C and as C++, warnings as errors (e.g.
  `cc -std=c99 -Werror` and `c++ -Werror` on a file including
  `crates/chiff-c/include/chiff.h`);
- in `dart/`: `dart format --set-exit-if-changed .`, `dart analyze`
  and `dart test` (which builds chiff-c through the package's hook).

Dependencies, transitive ones included, are under permissive licences
only; [AGENTS.md](../AGENTS.md) lists those allowed.

Before a change of a model's sound, and before a release, also
`cargo run -p chiff-tune --release -- verify`: every note's loudness,
pitch, evenness and time against limits
([README](../crates/chiff-tune/README.md#verify)). It is not part of the
tests, as it takes about a minute and times the sounds.

Two more checks run on GitHub for every pull request
([chiff-check](../crates/chiff-check/README.md)):

- no sound differs from main's in any bit, unless its instrument's
  `revision` rose; also `crates/chiff-check/against.sh` on any machine;
- Linux, macOS and Windows render every sound within 2^-20 of each other.

## What the tests cover

- **Shared pieces**: the random generator, the math wrappers, times and
  sample counts, levels, filters, loudness, curves, the additive and
  plucked synthesis, against reference values where the reference
  implementation has them.
- **Instruments**: each rendered instrument against reference sounds
  ([below](#reference-sounds)), plus rules such as pitches up to its
  limit and refused beyond it, its end at the length, chords in any
  order of pitches, silence for a chord of no pitches.
- **API**: setters and defaults, the renderer's checks and their order,
  `render_into` leaving the buffer as it is on error, error messages.
- **Timeline**: a plan's mix against its formula, any blocks and any
  start against the whole, no allocation while mixing
  (`tests/mixer_allocates_nothing.rs`).
- **C interface**: rendering as the Rust API does and freeing, error
  codes and messages, the message cut at a character, panics caught,
  the JSON request (every field, defaults, nulls, unknown fields
  refused, Hz read bit for bit), and the [examples of the C
  interface page](c-interface.md#examples) parsed as written.
- **Sync**: the header's error codes against the Rust list, both ways
  ([the header](c-interface.md#the-header)); `crates/chiff-c/NOTICE`
  the same as `crates/chiff/NOTICE`; the Dart package's error codes
  and functions against the header, both ways; `dart/LICENSE` against
  the licences of the crates built into the library.

## Reference sounds

The models come from an existing Dart implementation (see the
[README](../README.md)), and each is checked against it sample by
sample. The reference values are fixtures in `crates/chiff/fixtures/`
(the organ's in `crates/chiff-organ/tests/fixtures.txt`, CC BY-SA 4.0
like its data), plain text, one case a line, doubles and samples as
IEEE 754 bits in hex. A line holds either every sample of a sound
(`full`) or, for long sounds, its count, an FNV-1a 64 hash and the
samples at its start, middle and end (`hashed`). Each file's header
names the Dart version, the platform and libm it is recorded on, the
script that wrote it and the source revision, and the fields of each
kind of line.

- **On the fixtures' platform** (macOS on arm64, where libm's results
  match those the fixtures hold), every line matches bit for bit.
- **Elsewhere**, each sample of the `full` lines is within 2^-20
  (−120 dBFS) of the fixture's, chiff's promise across targets
  ([seeds and determinism](concepts.md#seeds-and-determinism)); libm
  results are within 2^-20, relative. The `hashed` lines are skipped
  there: they keep too few samples to check that promise.

Each test counts the lines it checked, so a fixture that loses lines
fails.

The planner's fixtures are of the same kind: `mix.txt` (placements,
clips and the samples of their mix, from Tontreffer's `NotesMixer`)
and `planner.txt` (Tontreffer's strums, notes and chords and their
mix; the organ's notes and melodies in
`crates/chiff-organ/tests/planner.txt`); see
[the planner](planner.md#fixtures-for-mixers). `timeline.txt` holds
pieces added and held to the peak limit by Tontreffer's `SongMix`.

### Regenerating fixtures

The fixture scripts are not part of this repository: they run in the
Dart implementation's checkout. To regenerate a file, run the script its
header names on macOS arm64 against the revision of the Dart
implementation to match, and replace the file whole; its header then
records that revision. A change of a model's output raises its
`revision`.
