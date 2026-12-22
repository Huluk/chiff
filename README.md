# chiff

Instrument and voice synthesis in Rust: physical and additive models of
instruments, rendered note by note. Give it an instrument, a pitch in Hz
and a length; it returns the sound as f32 samples at note loudness.
chiff does no I/O, starts no threads and keeps no global state, and the
same input renders the same samples.

The models come from the Dart synthesis of the Tontreffer app, which
they matched sample by sample; they are checked against reference
measures of those sounds ([testing](doc/testing.md#reference-sounds)).

## Status

Early and unreleased. The plain tone, the piano, the harp, the flute,
the clarinet, the guitar, the harpsichord and, with the optional
package `chiff-organ`, the organ render; voices and percussion are
planned for later versions, but the voice (its interface unstable)
and the hits of the claves and the metronome render already
([instruments](doc/instruments/), [roadmap](doc/roadmap.md)).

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
```

## Packages

- `crates/chiff`: the models and the Rust API.
- `crates/chiff-organ`: the Piteå organ stops for the organ, optional.
- `crates/chiff-c`: the C interface, `include/chiff.h`, as a static and
  a dynamic library ([C interface](doc/c-interface.md)).
- `dart`: the Dart package `chiff`, bindings to the C interface,
  built from source by its hook ([README](dart/README.md)).
- `crates/chiff-tune`: tuning chiff's constants to recordings, a tool
  that is never published ([README](crates/chiff-tune/README.md)). It
  reaches chiff's constants through `chiff`'s cargo feature `tuning`,
  off by default and outside semver.
- `crates/chiff-similarity`: how far chiff's renders are from reference
  sounds, a test and a report for every change of sound; never
  published ([README](crates/chiff-similarity/README.md)).

## Documentation

- [Architecture](ARCHITECTURE.md): the crates, modules and main
  decisions.
- [Concepts](doc/concepts.md): sounds, pitch, length, loudness, seeds,
  measured data.
- [Articulation](doc/articulation.md): runs, slurs, tonguing, chords,
  accents.
- [Instruments](doc/instruments/): one page each.
- [The planner](doc/planner.md): level 2, tracks planned into clips
  and placements.
- [Errors](doc/errors.md) and the [C interface](doc/c-interface.md).
- [Testing](doc/testing.md).
- The API reference: `cargo doc --open`.

## Licence

MIT (see [LICENSE](LICENSE)); code ported from the Dart SDK into
`crates/chiff` is BSD-3-Clause (see [NOTICE](crates/chiff/NOTICE)). Data
fitted to recordings carries its sources' credits
([CREDITS.md](CREDITS.md)). The organ stops measured on CC BY-SA
recordings are a separate, optional package, `crates/chiff-organ`,
under its own licence (see its [README](crates/chiff-organ/README.md)).
The C libraries link chiff and serde and carry their notices (see the
[chiff-c README](crates/chiff-c/README.md)).
