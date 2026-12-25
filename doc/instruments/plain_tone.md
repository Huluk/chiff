# Plain tone

`Instrument::PlainTone`: six harmonics falling as 1/n, at note loudness.
Model: `crates/chiff/src/instrument/plain_tone/`, on the additive
synthesis of `synth/additive.rs`.

- **Plays**: notes, with their own attack. No runs, chords or tonguing.
- **Options**: none.
- **Length**: fades in over 20 ms by a raised cosine, and out over 20 ms
  after the length ([a note's length](../concepts.md#a-notes-length)).
- **Seed**: no random parts; the seed changes nothing.
