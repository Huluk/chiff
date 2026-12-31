# Design

Why chiff is cut the way it is, and the rules its code keeps. What a caller has to
know is in [concepts](../concepts.md), where the code is in
[architecture](../../ARCHITECTURE.md).

## Two levels

| | Level 1: sounds | Level 2: tracks and timeline |
|---|---|---|
| Takes | an instrument configuration, Hz, length, seed; the notes of a chord | performers, events in µs with MIDI keys, a tuning table, A4 |
| Gives | one sound at note loudness, f32, whole | the distinct sounds a track needs, each with an id; a mixer pulled block by block |
| State | a `Renderer` holds the sample rate, data references and work buffers | `Session` (sample rate, A4, tuning), immutable `Track`s, `Timeline` |
| Pages | [concepts](../concepts.md) | [tracks](../tracks.md), [the timeline](../timeline.md), [the planner](planner.md) |

- *Level 1 first*: it holds the costly, instrument-specific synthesis,
  and each sound can be checked on its own. Level 2 holds the rules of
  when notes start and end, built on sounds that are right.
- *Slurs at level 2 alone*: up to 0.2 level 1 had runs too, `Sound::Run`, notes one after
  another in Hz. They were a second way to play a melody, with less: no weights, no gains, no
  emphasis. The owner dropped them for 0.3 (2026-12-31). A single track needs no timeline
  (`Session::render`), and `Pitch::Exact` takes any pitch. Inside, `plan/legato.rs` is what is
  left of them: notes joined into one clip.
- Rejected: level 2 only (a caller with Hz and lengths would need a tuning table
  and MIDI numbers for one sound); a whole song as a unit (it invites
  rendering a song ahead; level 2 renders only distinct sounds and mixes
  on demand).

## Numbers

Numbers are f64 for arithmetic and f32 at stated rounding points (each
sound's samples); no fused multiply-add; maps whose order reaches the
output keep insertion order. The library does no I/O, starts no threads
and keeps no global or lazy state.

## Measured data

Fitted numbers live where they are used. A model's few fitted curves (a
dozen points each) are `const` items in its source, each doc comment
naming the recordings it is fitted to. Large measured data (the organ's
stops) is a TSV under `crates/<crate>/data/` with shortest round-trip
decimal digits, headed by source, authors, licence, URL and the tool
that wrote it, which `build.rs` turns into `const` arrays; formulas stay
code. Every source has an entry in its crate's `CREDITS.md`, naming the
file it went into. Files are never read at run time.

Data published in a package of its own is passed in, never global: the
package (from the organ on, `chiff-organ`) exports its data as a value
of a type defined in `chiff`, which the caller hands to the renderer
through `Data` (`Renderer::with_data`). Asking for a sound whose data
is missing is [`MissingData`](../errors.md#errors-of-a-sound). `chiff` never
depends on a data package; the licence boundary is the package's folder
(`chiff-organ/data/`, and `chiff-organ/tests/planner.txt` made with it,
are CC BY-SA 4.0).

## Rules of a sound

- **Tonguing under `Join::Auto`**: a fraction is chosen from the flute's 0.3 and 0.45,
  or the clarinet's 0.4, for a note that follows another closely; from 0.3, 0.55 and 1,
  or 0.4, 0.63 and 1, for one that starts a phrase or stands alone in a track of
  `Style::Single`. It is the one nearest half the note's length divided by the attack
  time, on a log scale. The fraction is the quantity the models use and the one measured.
- **Level of short notes**: the clarinet, the organ, the voice and the plain tone take
  their level from 1.5 s of the note, the others from 580 ms, so that how long a note
  is held never changes how it begins.
- **Slurs** crossfade over a time fitted per register, at most 0.4 of either note.
- **A4 = 440 Hz as an axis**: where a model's fitted values depend on the note, they are
  read at the pitch's place on an equal-tempered axis with A4 = 440 Hz, fractions
  included. The axis only indexes the tables.
- **An accent's boost** ends at 48 dB: there the other notes are inaudible beside it, so
  a larger one is a caller's mistake. The bound also keeps the gain finite.
- **Emphasis 1** is as far as each instrument goes, not an equal change on all: a flute's
  low notes jump an octave when blown much harder, while a piano's hammer goes from about
  1 to 6 m/s. What lies past fortissimo, a string rattling or a note cracking, is another
  sound. It will never come to the harpsichord and the organ, whose sound hardly depends
  on how hard a key is pressed, nor to the plain tone, which has no player.

## API conventions

- Every public type but `Micros` (a plain newtype whose field is the
  value) is `#[non_exhaustive]`: enums may gain variants, structs
  fields, so nothing is built by a struct literal outside chiff.
- Structs are built by a constructor taking what is required, with
  chained setters for the rest; their fields are public for reading.
- All derive `Debug`, `Clone`, `PartialEq`; the enums without fields
  also `Copy`, `Eq`, `Hash`.
- The instrument set is a closed public enum, `Instrument`; the models
  behind it, their filters and the random generator are internal.
- A call of `arrange` returns what it decided, and nothing the caller already knew. So
  there are two groups. One *finds* something about the music and returns it as plain data,
  with nothing on how it is played: chords with the times they change at, a key, the
  places of ornaments, the keys to play a chord on. The other *writes* notes for a track
  and returns the track with them, in the other languages the new notes alone, each with
  its hand and level. In Dart and JavaScript the first are named `find…`, the second
  `arrange…`.
- Versions are 0.x.

## The interfaces to other languages

`chiff` has no dependencies and no `unsafe`; serde lives in `crates/chiff-json` and
the C layer in `crates/chiff-c`. `chiff-json` holds the mapping from `chiff::Error` to
the error codes, which C, Dart and JavaScript share; `chiff` knows nothing of either.
The JSON they take is in [JSON](json.md).

`chiff.h` is written by hand. A test checks it against the Rust code:
every error code the header defines is in the Rust list under the same
name and number, and every code in the list is defined in the header.
In `dart/`, a test checks every function the header declares and every
struct it defines against the Dart bindings, both ways.

When the C surface grows, cbindgen can write the header instead: run by
hand, a dependency of no crate, with a CI step that regenerates the
header and fails on any difference from the one checked in.
