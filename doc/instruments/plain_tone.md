# Plain tone

Six harmonics falling as 1/n: a neutral sound, for a reference or a test.

```rust
let instrument = Instrument::PlainTone(PlainTone::default());
```

- **Plays**: notes, melodies and harmonies.
- **Options**: none.
- **Length**: fades in over 20 ms, and out over 20 ms after its length.
- **Seed**: changes nothing.
