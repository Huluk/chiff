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
The plain tone, the piano, the harp, the flute, the clarinet, the
guitar, the harpsichord and, with the optional package `chiff-organ`,
the organ render, as do the hits of the claves and the metronome. The
voice renders too, but is **unstable**: its options and its sound may
change in any release
([instruments][instruments],
[roadmap][roadmap]).

## Install

```sh
cargo add chiff
cargo add chiff-organ   # optional: the organ's stops, data CC BY-SA 4.0
cargo add chiff-arrange   # optional: writes both hands' notes and ornaments
cargo add chiff-midi    # optional: reads MIDI files into tracks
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

- `crates/chiff`: the models and the Rust API.
- `crates/chiff-organ`: the Piteå organ stops for the organ, optional.
- `crates/chiff-arrange`: writes notes for chiff to play, a left hand
  under a melody, a fuller right hand, chords and ornaments, optional ([README][chiff-arrange-readme]).
- `crates/chiff-midi`: reads MIDI files into tracks for chiff to play,
  optional ([README](https://github.com/Huluk/chiff/blob/main/crates/chiff-midi/README.md)).
- `crates/chiff-json`: the JSON requests and error codes that the
  interfaces to other languages share, never published
  ([README](crates/chiff-json/README.md)).
- `crates/chiff-c`: the C interface, `include/chiff.h`, as a static and
  a dynamic library ([C interface][c-interface]).
- `dart`: the Dart package `chiff`, over the C interface, built from
  source by its hook, and on the web over `crates/chiff-wasm`
  ([README][dart-readme]).
- `js`: the JavaScript package `chiff` for the browser, not published: a
  player and the synthesis as WebAssembly, built from `crates/chiff-wasm`
  ([README](js/README.md)).
- `crates/chiff-tune`: tuning chiff's constants to recordings, a tool
  that is never published ([README][chiff-tune-readme]). It
  reaches chiff's constants through `chiff`'s cargo feature `tuning`,
  off by default and outside semver.
- `crates/chiff-check`: compares chiff's sounds with another version's
  and between platforms, never published
  ([README](crates/chiff-check/README.md)).

## Documentation

- [Architecture][architecture]: the crates, modules and main
  decisions.
- [Concepts][concepts]: sounds, pitch, length, loudness, seeds,
  measured data.
- [Articulation][articulation]: runs, slurs, tonguing, chords,
  accents.
- [Instruments][instruments]: one page each.
- [The planner][planner]: level 2, how tracks are played.
- [The timeline][timeline]: tracks and finished audio, rendered
  while they play and mixed block by block.
- [Errors][errors] and the [C interface][c-interface].
- [Tried and set aside][tried]: what did not make it into the sounds,
  and why.
- [Testing][testing] and
  [releasing][releasing].
- The API reference: [docs.rs/chiff](https://docs.rs/chiff), or
  `cargo doc --open`.

## Licence

MIT (see [LICENSE][license]). Data
fitted to recordings carries its sources' credits
([CREDITS.md][credits], and for the notes `chiff-arrange` writes
[its own][arrange-credits]). The organ stops measured on CC BY-SA
recordings are a separate, optional package, `crates/chiff-organ`,
under its own licence (see its [README][chiff-organ-readme]).
The C libraries link chiff and serde and carry their notices (see the
[chiff-c README][chiff-c-readme]).

[instruments]: https://github.com/Huluk/chiff/tree/main/doc/instruments/
[roadmap]: https://github.com/Huluk/chiff/blob/main/doc/roadmap.md
[c-interface]: https://github.com/Huluk/chiff/blob/main/doc/c-interface.md
[dart-readme]: https://github.com/Huluk/chiff/blob/main/dart/README.md
[chiff-tune-readme]: https://github.com/Huluk/chiff/blob/main/crates/chiff-tune/README.md
[architecture]: https://github.com/Huluk/chiff/blob/main/ARCHITECTURE.md
[concepts]: https://github.com/Huluk/chiff/blob/main/doc/concepts.md
[articulation]: https://github.com/Huluk/chiff/blob/main/doc/articulation.md
[planner]: https://github.com/Huluk/chiff/blob/main/doc/planner.md
[timeline]: https://github.com/Huluk/chiff/blob/main/doc/timeline.md
[errors]: https://github.com/Huluk/chiff/blob/main/doc/errors.md
[testing]: https://github.com/Huluk/chiff/blob/main/doc/testing.md
[tried]: https://github.com/Huluk/chiff/blob/main/doc/tried.md
[changelog]: https://github.com/Huluk/chiff/blob/main/CHANGELOG.md
[releasing]: https://github.com/Huluk/chiff/blob/main/doc/releasing.md
[license]: https://github.com/Huluk/chiff/blob/main/LICENSE
[credits]: https://github.com/Huluk/chiff/blob/main/CREDITS.md
[arrange-credits]: https://github.com/Huluk/chiff/blob/main/crates/chiff-arrange/CREDITS.md
[chiff-organ-readme]: https://github.com/Huluk/chiff/blob/main/crates/chiff-organ/README.md
[chiff-arrange-readme]: https://github.com/Huluk/chiff/blob/main/crates/chiff-arrange/README.md
[chiff-c-readme]: https://github.com/Huluk/chiff/blob/main/crates/chiff-c/README.md
