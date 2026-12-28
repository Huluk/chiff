# Guitar

An archtop, a western flat-top or a classical guitar, plucked or strummed.

```rust
let steel = Instrument::Guitar(Guitar::default());
let nylon = Instrument::Guitar(Guitar::default().kind(GuitarKind::Classical));
```

- **Plays**: notes, [chords](../articulation.md#chords) as strums, tracks of strums,
  melodies and harmonies. Chiff can make up a [bass and broken
  chords](../arranging.md#fingerstyle-guitar) under its tune. No runs or tonguing.
- **Length**: a string rings for its length, then a hand stops it and the body rings
  out, over 400 ms.

| Option | Values | Default |
|---|---|---|
| `kind` | `ArchTop` (steel), `FlatTop` (steel), `Classical` (nylon) | `FlatTop` |
| `attack` | `Pick`, `Finger` | a finger for a note; for a strum a pick on steel, the thumb on nylon |

A note is played on the string where it lies lowest on the neck, a chord from the highest
note down, one to a string. The strings are tuned E2 A2 D3 G3 B3 E4; below E2 a string
is tuned down.

## Strums

`Direction::Rising` is the down-stroke, from the lowest string, `Falling` the up-stroke.

- With a pick a down-stroke over six strings takes 44 ms, speeding up as it goes. An
  up-stroke is a fifth faster.
- With the thumb it takes about 20 ms a string.
- A stronger stroke is a little faster.

Leave room for the strum in the chord's length, or it is
[`InvalidSpread`](../errors.md#invalidspread). `Chord::natural_offsets` gives the starts.

## Emphasis

`Note::emphasis` is how strongly a string is plucked, from −1 to 1. It changes the
[tone, not the level](../articulation.md#emphasis): a gentle pluck is duller, a strong
one brighter, by 7 dB at 1 kHz.

## Note ends

A hand stops the string within some 80 ms, and the body rings out. The hand itself is
barely heard. In a track of `Style::Strums` the next stroke stops all strings of the one
before.

## Seed

Seed 0 is the middle of all that varies. Any other seed draws a stroke of its own: its
speed, the gaps, the level of each string, where the hand plucks. Loudness and length
stay. For strums that differ use [`Variation::PerSound`](../tracks.md#variation).

Fitted to recordings named in the [credits](../../CREDITS.md);
[how it is built](../dev/instruments/guitar.md).
