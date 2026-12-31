# Harpsichord

A harpsichord with four stops to draw.

```rust
let full = Instrument::Harpsichord(Harpsichord::default());
let lute = Instrument::Harpsichord(
    Harpsichord::default().registration(HarpsichordRegistration::LUTE),
);
```

- **Plays**: notes, [chords](../articulation.md#chords), melodies and harmonies. No slurs
  or tonguing.
- **Ornaments**: [a style of its own](../arranging.md#choosing), each note as loud as any
  other.
- **Length**: a key is held for its length, then let go, over 400 ms, in the bass up to
  812 ms.

| Option | Values | Default |
|---|---|---|
| `registration` | the stops drawn | `HarpsichordRegistration::FULL` |

## Stops

| Stop | Sound |
|---|---|
| `Back8` | round: plucked further from the end of the strings |
| `Front8` | more nasal: plucked nearer their end |
| `Choir4` | an octave higher |
| `Lute8` | dry: muted by pads |

| Preset | Stops |
|---|---|
| `SINGLE` | `Back8` |
| `DOUBLE` | `Back8`, `Front8` |
| `FULL` | `Back8`, `Front8`, `Choir4` |
| `LUTE` | `Lute8` |

`HarpsichordRegistration::new(&[..])` draws any others. None at all is
[`InvalidRegistration`](../errors.md#errors-of-a-sound). More stops change the colour
of a note, not its level.

## Release

The strings are damped, and the jacks fall back with a short noise, the same for every
note. In a track each note has its own
([how notes end](../tracks.md#how-notes-end)).

## Seed

The seed varies the thud of key and jack, and their noise in a release. The strings stay
the same. Any seed but 0 gives a thud of its own, so repeated notes can differ.

Fitted to recordings named in the [credits](../../CREDITS.md);
[how it is built](../dev/instruments/harpsichord.md).
