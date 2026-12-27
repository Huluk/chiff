# Cello

A bowed cello. **New**: its sound will still change.

```rust
let cello = Instrument::Cello(Cello::default().vibrato(0.7));
```

- **Plays**: notes and [runs](../articulation.md#steps-of-a-run). No chords, and no
  tracks yet but of single notes (`Style::Single`).
- **Length**: a note is bowed for its length, then the string and the wood ring on for
  600 ms.

| Option | Values | Default |
|---|---|---|
| `vibrato` | a share of a cellist's usual one, 0 (straight) to 1 | 1 |

A vibrato outside 0 to 1 is [`InvalidVibrato`](../errors.md#errors-of-a-sound).

## Bowing

- A slurred note stays on its bow, and the finger moves to the new pitch.
- Any other note turns the bow.
- `Join::Auto` slurs a note where it or the one before is shorter than 180 ms.
- A tongued onset is a bow that catches the string sooner.
- In a rest of up to 300 ms the bow stays on the string: a dip, no silence.

## Phrasing

A run of more than one bow is phrased by its notes alone; there is no option to it.

- A phrase of about 6 s ends where a long note, a leap or a rest sets it apart. It grows
  to its highest note in its later part, then falls.
- Each note grows into the next. The last of a phrase starts soft and fades.
- Notes parted by rests, and short ones that repeat their pitch, fade each by itself.

So the notes of a run are not all equally loud: most lie below
[note loudness](../concepts.md#loudness), some up to 3 dB above.

## Vibrato

At 1 it swings around 15 cents each way on the lowest notes and 22 from A4 up, at around
5.6 Hz, no swing quite like the next. The open C string does not swing.

Fitted to recordings named in the [credits](../../CREDITS.md);
[how it is built](../dev/instruments/cello.md).
