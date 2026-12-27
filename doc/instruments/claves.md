# Claves

Two hardwood sticks struck together, plain or accented.

```rust
let hit = Sound::Hit(Hit::new(Instrument::Claves(Claves::default())));
```

- **Plays**: hits, and tracks of them (`Style::Hits`).
- **Options**: none.
- **Accent**: 5 dB louder, and brighter.
- **Length**: 250 ms.

Hits come at [hit loudness](../concepts.md#loudness), softer than notes.

## Seed

The seed varies the noise of the sticks a little; the tone stays the same.

Fitted to recordings named in the [credits](../../CREDITS.md).
