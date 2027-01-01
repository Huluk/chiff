# Piano

A grand piano or an upright, struck softly to loudly, with the pedal up, down or in between.

```rust
let grand = Instrument::Piano(Piano::default());
let upright = Instrument::Piano(Piano::default().kind(PianoKind::Upright));
```

- **Plays**: notes, [chords](../articulation.md#chords), melodies and harmonies. No slurs
  or tonguing.
- **Length**: a key is held for its length, then its damper falls, over 300 ms, in the
  bass up to 406 ms. Keys above D♯6 have no damper and fade out over 2 s.

| Option | Values | Default |
|---|---|---|
| `kind` | `Grand`, `Upright` | `Grand` |

## Upright

Its bass and tenor are duller than the grand's, its treble above C5 brighter. Its
overtones fall about twice as fast at first, and its case is heard ringing along with
every key.

## Emphasis

`Note::emphasis` is how hard a key is struck, from −1, a pianissimo, to 1, a
fortissimo. It changes the [tone, not the level](../articulation.md#emphasis): a hard
strike is brighter and speaks sooner, and the hammer is heard. At C4 the partials near
2 kHz rise by 13 dB at 1 and fall by 29 dB at −1 on the grand, by 9 and 20 on the
upright.

## Pedal

With the pedal down a note dies away more slowly and the other strings ring along softly.
Each note and each chord says for itself:

```rust
let ringing = Note::new(grand, 261.63, ms(900)).pedal(PianoPedal::DOWN);
```

| `PianoPedal` | Sounds |
|---|---|
| `UP`, 0 % | each note stops as its key comes up, the default |
| `percent(50)` | the dampers brush the strings: notes go on softer once their key is up, low ones for longer |
| `DOWN`, 100 % | all strings ring freely |

- With the pedal down the note is let go at its length, where the pedal comes up. Partly
  down it is the key that comes up there, and the note goes on by itself, for 2 s at most.
- Up to 25 % it sounds as up, from 75 % on as down.
- In a track, say when the pedal goes down and comes up instead:
  [`Track::pedal`](../tracks.md#the-pianos-pedal). [Live](../live.md#events) it is an event.
- A note or chord of any other instrument refuses it, as
  [`Unsupported { .., Pedal }`](../errors.md#unsupported). In a track it changes nothing
  there, so a pedal may be set whatever plays the part.

## Release

The damper stops the strings, sooner in the treble than in the bass, and the action falls
back with a quiet noise. In a track each note has its own
([how notes end](../tracks.md#how-notes-end)).

## Seed

The seed varies the knock of the action and, a little, how the case rings. The strings
stay the same. Any seed but 0 gives a knock of its own, so repeated notes can differ.

## Limits

- No soft pedal. In a track, a pedal pressed or lifted while a key is down is heard from
  where the key comes up.
- The upright's pedal and dampers are the grand's.

Fitted to recordings named in the [credits](../../CREDITS.md);
[how it is built](../dev/instruments/piano.md).
