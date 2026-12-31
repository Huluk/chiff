# Harp

A concert harp or a folk harp, plucked with the fingertips.

```rust
let concert = Instrument::Harp(Harp::default());
let folk = Instrument::Harp(Harp::default().kind(HarpKind::Folk));
```

- **Plays**: notes, [chords](../articulation.md#chords) as rolls, strums, melodies and
  harmonies. No slurs or tonguing.
- **Length**: a string rings for its length, then a hand stops it, over 300 ms.

| Option | Values | Default |
|---|---|---|
| `kind` | `Concert`, `Folk` | `Concert` |

## Folk harp

It has strings of its own, C2 to A6; outside that range the nearest string is tuned to
the note. Notes below C3 have less depth than the concert harp's.
[Left hands](../arranging.md#left-hand) made up for it differ too.

## Rolls

A chord is rolled, 35 ms from one string to the next, a little unevenly: nine notes take
280 ms. A [seed](#seed) other than 0 rolls it up to twice as quickly, never slower. Leave
room for that in the chord's length, or it is
[`InvalidSpread`](../errors.md#invalidspread). `Chord::natural_offsets` gives the starts,
`Direction::Falling` rolls from the top.

## Emphasis

`Note::emphasis` is how strongly a string is plucked, from −1 to 1. It changes the
[tone, not the level](../articulation.md#emphasis): a strong pluck is brighter and dies away
sooner, a gentle one is duller and rings longer. Each string of a chord takes its own.

```rust
let strong = Note::new(concert, 220.0, Micros::from_millis(1500)).emphasis(1.0);
```

## Release

The hand stops the strings within some 65 ms, and the body of the harp rings out. In a
track every note is stopped at its written end, so write a string that is to ring on as
long as it rings.

## Seed

No two plucks of a string are alike, and the seed says which one sounds: its partials
are a little stronger or weaker and die away faster or slower. The loudness stays. For
a repeated note that sounds different each time use
[`Variation::PerSound`](../tracks.md#variation).

Seed 0 rolls a [chord](#rolls) at its slowest, all strings as strong. Any other seed draws a
roll of its own: its speed, the gaps, and the level of each string.

So do the chords of a [left hand](../arranging.md#left-hand) and the
[ornaments](../arranging.md#ornaments) that are chords: they take the seed and the
variation of the track they are made for, so set both before. A chord event in a harmony is
struck at once; another seed plucks its strings up to 6 ms apart and not equally loud.

Fitted to recordings named in the [credits](../../CREDITS.md);
[how it is built](../dev/instruments/harp.md).
