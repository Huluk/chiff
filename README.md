# chiff

Instrument and voice synthesis in Rust: physical and additive models of
instruments, rendered note by note. Give it an instrument, a pitch in Hz
and a length; it returns the sound as f32 samples at note loudness.
chiff does no I/O, starts no threads and keeps no global state, and the
same input renders the same samples.

The models come from the Dart synthesis of the Tontreffer app; version
0.1 matched it sample by sample.

## Status

Early: versions are 0.x, and a minor one (0.3) may break the interface
([changelog][changelog]).
It plays the piano, the harp, the harpsichord, the guitar, the flute, the
clarinet, the claves, a metronome, a plain tone and, with the optional
package `chiff-organ`, the organ. The cello is new and its sound will still
change. The voice is **unstable**: its options and its sound may change in any
release ([instruments][instruments]).

## Install

```sh
cargo add chiff         # with --features arrange: also writes notes to play
cargo add chiff-organ   # optional: the organ's stops, data CC BY-SA 4.0
```

## Example

```rust
use chiff::{Chord, Harp, Instrument, Micros, Renderer, Sound};

let mut renderer = Renderer::new(48_000).expect("a supported rate");
let chord = Chord::new(
    Instrument::Harp(Harp::default()),
    vec![220.0, 277.18, 329.63],
    Micros::from_millis(2_000),
);
let sound = renderer.render(&Sound::Chord(chord)).expect("a valid chord");
assert_eq!(sound.sample_rate, 48_000);
// Let go after 2 s; the release follows.
assert_eq!(sound.held, 96_000);
```

## Packages

- `crates/chiff`: the models and the Rust API. Its feature `arrange`, off by
  default, adds the module `chiff::arrange`, which writes notes to play: a left
  hand under a melody, a fuller right hand, chords for a tune, a guitar's strums
  and ornaments
  ([arranging][arranging]).
- `crates/chiff-organ`: the Piteå organ stops for the organ, optional.
- `crates/chiff-midi`: reads MIDI files into tracks for chiff to play, and a keyboard
  played live, optional, not published yet ([README](https://github.com/Huluk/chiff/blob/main/crates/chiff-midi/README.md)).
- `crates/chiff-play`: a program that plays the instruments from a MIDI keyboard
  ([README](https://github.com/Huluk/chiff/blob/main/crates/chiff-play/README.md)).
- `crates/chiff-c`: the C interface, `include/chiff.h`, as a static and
  a dynamic library ([C interface][c-interface]).
- `dart`: the Dart package `chiff`, over the C interface, built from
  source by its hook, and on the web over `crates/chiff-wasm`
  ([README][dart-readme]).
- `js`: the JavaScript package `chiff` for the browser, not published: a
  player and the synthesis as WebAssembly, built from `crates/chiff-wasm`
  ([README](js/README.md)).

The other crates are tools and parts of these ([architecture][architecture]).

## Documentation

Using chiff, best in this order:

- [Concepts][concepts]: sounds, pitch, length, loudness, seeds.
- [Articulation][articulation]: runs, slurs, tonguing, chords, accents, emphasis.
- [Tracks][tracks]: notes over time, and how they are played.
- [The timeline][timeline]: a whole piece, rendered while it plays, stereo, and a room to sound in.
- [Playing live][live]: keys struck and let go as they come, from a MIDI keyboard say.
- [Arranging][arranging]: left and right hands, chords, ornaments, expression,
  uneven chords and rubato made up for a tune.

To look up:

- [Instruments][instruments], one page each.
- [Errors][errors].
- The Rust API: [docs.rs/chiff](https://docs.rs/chiff), or `cargo doc --open`.
- The [C interface][c-interface], [Dart][dart-readme] and
  [JavaScript](js/README.md), and the [JSON][json] all three take.

To work on chiff itself, start [here][dev].

## Licence

MIT (see [LICENSE][license]). Data
fitted to recordings carries its sources' credits
([CREDITS.md][credits]). The organ stops measured on CC BY-SA
recordings are a separate, optional package, `crates/chiff-organ`,
under its own licence (see its [README][chiff-organ-readme]).
The C libraries link chiff and serde and carry their notices (see the
[chiff-c README][chiff-c-readme]).

[instruments]: https://github.com/Huluk/chiff/tree/main/doc/instruments/
[c-interface]: https://github.com/Huluk/chiff/blob/main/doc/c-interface.md
[dart-readme]: https://github.com/Huluk/chiff/blob/main/dart/README.md
[architecture]: https://github.com/Huluk/chiff/blob/main/ARCHITECTURE.md
[concepts]: https://github.com/Huluk/chiff/blob/main/doc/concepts.md
[articulation]: https://github.com/Huluk/chiff/blob/main/doc/articulation.md
[tracks]: https://github.com/Huluk/chiff/blob/main/doc/tracks.md
[live]: https://github.com/Huluk/chiff/blob/main/doc/live.md
[arranging]: https://github.com/Huluk/chiff/blob/main/doc/arranging.md
[json]: https://github.com/Huluk/chiff/blob/main/doc/dev/json.md
[dev]: https://github.com/Huluk/chiff/blob/main/doc/dev/README.md
[timeline]: https://github.com/Huluk/chiff/blob/main/doc/timeline.md
[errors]: https://github.com/Huluk/chiff/blob/main/doc/errors.md
[changelog]: https://github.com/Huluk/chiff/blob/main/CHANGELOG.md
[license]: https://github.com/Huluk/chiff/blob/main/LICENSE
[credits]: https://github.com/Huluk/chiff/blob/main/CREDITS.md
[chiff-organ-readme]: https://github.com/Huluk/chiff/blob/main/crates/chiff-organ/README.md
[chiff-c-readme]: https://github.com/Huluk/chiff/blob/main/crates/chiff-c/README.md
