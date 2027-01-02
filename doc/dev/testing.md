# Testing

How chiff is checked: unit tests per piece, every sound against the
version before, and the checks every change passes.

## Checks

Every commit passes:

- `cargo fmt --check`;
- `cargo clippy --workspace --all-targets -- -D warnings`, once with the
  default features and once more with `--all-features`, and
  `cargo clippy -p chiff --all-targets -- -D warnings` with and without
  `--features tuning` (the workspace's `chiff-tune` turns it on);
- `cargo test -p chiff`, without `tuning` and `arrange`;
- `cargo test --workspace --all-features`, in debug and in release
  (`--release`), the organ of `chiff-c` being a feature;
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`;
- `cargo package`, which builds the crate as published;
- the header compiles as C and as C++, warnings as errors (e.g.
  `cc -std=c99 -Werror` and `c++ -Werror` on a file including
  `crates/chiff-c/include/chiff.h`);
- in `dart/`: `dart format --set-exit-if-changed .`, `dart analyze`
  and `dart test` (which builds chiff-c through the package's hook);
- `js/build.sh organ`, then in `dart/`:
  `dart test -p chrome -c dart2js,dart2wasm`, in Chrome or what
  `CHROME_EXECUTABLE` names;
- `js/build.sh`, then in `js/`: `npm ci` and `npm test`, which plays in
  Chrome ([README](../../js/README.md#building)).

Dependencies, transitive ones included, are under permissive licences
only; [AGENTS.md](../../AGENTS.md) lists those allowed.

Before a change of a model's sound, and before a release, also
`cargo run -p chiff-tune --release -- verify`: every note's loudness,
pitch, evenness and time against limits
([README](../../crates/chiff-tune/README.md#verify)). It is not part of the
tests, as it takes about a minute and times the sounds.

More checks run on GitHub for every pull request
([chiff-check](../../crates/chiff-check/README.md)):

- no sound differs from main's in any bit, unless its instrument's
  `revision` rose; also `crates/chiff-check/against.sh` on any machine;
- Linux, Windows and WebAssembly render every sound within 2^-20 of each
  other.

The tests of the Rust crates run there too, on each platform, those of the
Dart and the JavaScript package on Linux and in Chrome, and `chiff-tune
verify` but for its times. The version of Dart is set in
`.github/workflows/checks.yml`.

macOS joins them only on request, for a change of a model's sound: on
GitHub under Actions, Checks, "Run workflow" with the branch, or
`gh workflow run checks.yml --ref BRANCH`.

## What the tests cover

- **Shared pieces**: the random generator, times and sample counts,
  levels, filters, loudness, curves, glides and formants, against
  [expected values](#expected-values).
- **Instruments**: rules such as pitches up to its limit and refused
  beyond it, its end at the length, chords in any order of pitches,
  silence for a chord of no pitches, what a seed varies.
- **Every sound by itself** (`crates/chiff-check/src/faults.rs`): no
  click, gap, sudden end, silence or peak above −1 dBFS in any of
  chiff-check's sounds, and that such faults are heard when planted.
- **Repeated notes** (`crates/chiff-check/src/repeats.rs`): a key struck twice on
  every instrument leaves no hole, no click and no weakened second note
  ([limits](../../crates/chiff-check/README.md#does-a-repeated-note-break)).
- **Tunes** (`crates/chiff-check/src/tunes.rs`): in 20 tunes played with ornaments and an
  expression on guitars, harp, harpsichord and piano, no note is much softer or louder than both
  its neighbours or weak where it starts
  ([what is listed](../../crates/chiff-check/README.md#does-a-tune-come-out-even)).
- **API**: setters and defaults, the renderer's checks and their order,
  `render_into` leaving the buffer as it is on error, error messages.
- **Attack points** (`crates/chiff-check/tests/attack_points.rs`): where
  `Renderer::attack_point` puts a note's start against where the rendered note first comes
  within 10 dB of its level. The function reads the curves the models start by
  (`crates/chiff/src/synth/attack_point.rs`), so a model that starts its notes otherwise has
  to change both; the test tells. It leaves out breath, chiff and thud, the ringing of a
  body, the swell box and what the seed varies. The flute above C7 is left out of the test:
  there its breath is heard some 40 ms before the tone. In tracks the
  test follows the pitch of each note in the rendered sound: its first partial comes within
  10 dB, or, slurred, the tone passes the middle between the two pitches, at the written
  start, the lead-in counted: within 8 ms by the median. Which note of a roll is on the
  beat is tested beside the planner
  (`crates/chiff/src/plan/tests/attack_points.rs`).
- **Interface**: `doc/interface/`, every public type and function of
  `chiff`, against its source, so that a change to the interface shows in a
  pull request; written anew by
  `CHIFF_WRITE_INTERFACE=1 cargo test -p chiff-check --test interface`.
- **Timeline**: a track's mix against its plan's formula, the peak limit against
  its rule, any blocks and any
  start against the whole, no allocation while mixing
  (`tests/mixer_allocates_nothing.rs`), tracks rendered on demand, on
  several threads and while played, against their plans' mix.
- **Live**: each instrument's note played live against the same one rendered whole, its release
  included; slurs against a track's; blocks of any size, the pedal, late or no rendering, no allocation while playing
  (`tests/live_allocates_nothing.rs`); a keyboard's messages (`crates/chiff-midi/tests/live.rs`).
  `crates/chiff-play` is outside the workspace: `cargo clippy` in its folder.
- **Loudness**: the estimate of a track and of a timeline against what is
  measured once rendered.
- **C interface**: rendering as the Rust API does and freeing, error
  codes and messages, the message cut at a character, panics caught,
  the JSON request (every field, defaults, nulls, unknown fields
  refused, Hz read bit for bit), and the [examples of the
  JSON page](json.md#examples) parsed as written.
- **JavaScript**: the classes in Node; the player in Chrome, a piece played
  sample by sample as its timeline has it, seeking and pausing without a
  click, a refused piece, a missing module (`js/test/`).
- **Dart**: the API natively and in Chrome, compiled to JavaScript and to
  WebAssembly; in Chrome also loading, all error codes, sounds against the
  native ones, and timers, a seek and a dispose between two sounds.
- **Sync**: the header's error codes against the Rust list, both ways
  ([design](design.md#the-interfaces-to-other-languages)); the Dart package's error codes
  and functions against the header, both ways; `dart/LICENSE` against
  the licences of the crates built into the library.

## Sounds

No sounds are stored. Whether one changed is told by rendering it twice,
now and as main has it, on one machine
([chiff-check](../../crates/chiff-check/README.md)):

- A change that is not meant to alter a sound alters no bit.
- A change that is meant raises the instrument's `revision`, and its pull
  request says what sounds different. Whether it sounds better is for
  `chiff-tune verify`, `chiff-tune compare` and ears.

Up to version 0.1 every sound was checked against the Dart implementation
the models come from (see the [README](../../README.md)), sample by sample.
Sounds may differ from it since.

## Expected values

The fixtures in `crates/chiff/fixtures/` (the organ's in
`crates/chiff-organ/tests/planner.txt`, CC BY-SA 4.0 like its data) hold
values too many to write into the tests: plain text, one case a line,
doubles and samples as IEEE 754 bits in hex, the fields of each kind of
line in the header. Whole numbers match exactly, others within 2^-20 on
every platform. Each test counts the lines it checked, so a fixture that
loses lines fails.

- `values.txt`: pitches in Hz as notes.
- `time.txt`, `synth.txt`: sample counts, pieces of the synthesis.
- `planner.txt`: tracks, and the clips and placements planned for them;
  `mix.txt`: placements, clips and the samples of their mix
  ([the planner](planner.md#fixtures)).

The Dart implementation wrote them first; they are chiff's own now. A
rule changed on purpose changes its lines, by hand or by replacing the
case, and the pull request says so.
`crates/chiff-c/fixtures/piece.txt`, a piece's mix for the Dart package to
compare with, is written anew by
`CHIFF_WRITE_FIXTURES=1 cargo test -p chiff-c mixes_the_piece`; it changes
with the sounds in it.
