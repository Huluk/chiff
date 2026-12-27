# Metronome

A metronome's click, plain or accented.

```rust
let click = Sound::Hit(Hit::new(Instrument::Metronome(Metronome::default())));
```

- **Plays**: hits, and tracks of them (`Style::Hits`).
- **Options**: none.
- **Accent**: a major third higher (2 kHz, not 1.6) and 3 dB louder.
- **Length**: 30 ms.
- **Seed**: changes nothing.

Hits come at [hit loudness](../concepts.md#loudness), softer than notes.
