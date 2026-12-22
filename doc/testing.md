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
[README](../README.md)), and were checked against it sample by sample
until chiff took over. Each instrument's sound is now checked against
reference measures (`crates/chiff-similarity`): a few notes per
instrument across its range, a chord, a run or a hit where it plays
them, and ways of playing them (a flute kind alone, a pick or a
finger, a falling roll, an accent, offsets, a tongued note, a detached
touch, a seed), rendered at 44.1 kHz (one at 48 kHz) and measured for
length, level, peak, onset, the pitch at each probe with the power at it
(partial) and an octave or a twelfth below it (below), the spectral
centroid and the level per octave band. The first references are the measures of chiff's renders
when they still matched the Dart sample by sample. The test fails only
beyond limits that catch a gross fault (a wrong pitch, silence,
clipping, a large jump in brightness); the limits and why are in
[its README](../crates/chiff-similarity/README.md#limits). The organ's
references are in `crates/chiff-organ/tests/similarity.tsv` (CC BY-SA
4.0, as its data).

Every pull request that changes a sound runs the report and shows its
table:

```sh
cargo run -p chiff-similarity --release --features organ
```

A change of sound that is meant and goes beyond a limit writes the
references anew (`--write`), named in its pull request. Any change of a
model's output, within the limits or not, raises its `revision`.

## Reference values

The shared pieces (the random generator and seeds, times, the libm
calls, filters, loudness, curves, glides) and the planner keep reference
values from the Dart implementation: fixtures in `crates/chiff/fixtures/`,
plain text, one case a line, doubles and samples as IEEE 754 bits in hex.
A line holds either every sample of a sound (`full`) or its count, an
FNV-1a 64 hash and the samples at its start, middle and end (`hashed`).
Each file's header names the Dart version, the platform and libm it was
recorded on, the script that wrote it and the source revision, and the
fields of each kind of line. Each sample is within 2^-20 (−120 dBFS) of
the fixture's, and each libm result within 2^-20 relative, on every
target; of a `hashed` line the count and the samples kept are checked,
not the hash. Each test counts the lines it checked, so a fixture that
loses lines fails.

`mix.txt` holds placements, clips and the samples of their mix, from
Tontreffer's `NotesMixer`, and `planner.txt` Tontreffer's strums,
notes and chords and the clips it plans for them; see [the
planner](planner.md#fixtures-for-mixers).

### Regenerating fixtures

The fixture scripts are not part of this repository: they run in the
Dart implementation's checkout. To regenerate a file, run the script its
header names on macOS arm64 against the revision of the Dart
implementation to match, and replace the file whole; its header then
records that revision.
