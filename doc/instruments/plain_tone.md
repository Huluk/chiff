# Plain tone

`Instrument::PlainTone`: six harmonics falling as 1/n, at note loudness.
Model: `crates/chiff/src/instrument/plain_tone/`, on the additive
synthesis of `synth/additive.rs`.

- **Plays**: notes, with their own attack. No runs, chords or tonguing.
- **Options**: none.
- **Length**: ends at the length, with raised-cosine fades of 20 ms
  within it ([a note's length](../concepts.md#a-notes-length)).
- **Highest pitch**: below half the sample rate.
- **Seed**: no random parts; the seed changes nothing.
