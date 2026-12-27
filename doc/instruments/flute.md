# Flute

Bass, alto and concert flute and the piccolo, blended by pitch or one alone.

```rust
let flute = Instrument::Flute(Flute::default());
let straight_alto = Instrument::Flute(
    Flute::default().sound(FluteSound::Only(FluteKind::Alto)).vibrato(0.0),
);
```

- **Plays**: notes, [runs](../articulation.md#steps-of-a-run) tongued or slurred,
  melodies and harmonies. No chords.
- **Length**: a note is blown for its length, then fades out over 80 ms, its breath over
  150 ms; in a run and in a track both over 80 ms.

| Option | Values | Default |
|---|---|---|
| `sound` | `FluteSound::Blend`, `FluteSound::Only(kind)` | `Blend` |
| `vibrato` | a share of the recorded one, 0 (straight) to 1 | 1 |

A vibrato outside 0 to 1 is [`InvalidVibrato`](../errors.md#errors-of-a-sound).

## Kinds

| Kind | Range (`FluteKind::range`) | Alone in the blend |
|---|---|---|
| `Bass` | C3 to B4 | up to C3 |
| `Alto` | G3 to B4 | at F♯3 |
| `Concert` | B3 to B6 | C4 to F♯6 |
| `Piccolo` | D5 to A♯7 | from C7 |

Between, one kind hands over to the next. A kind alone plays outside its range too, but
nothing is fitted there.

## Vibrato

It sets in 300 ms after the start of a note and grows for 300 ms more, so a short note
has none. At 1 a concert flute swings 12.5 cents each way at 4.7 Hz. A larger share is
also breathier.

## Tonguing

Where `Join::Auto` tongues a note, it speaks in 0.3 or 0.45 of the flute's own attack
time after a close note, and in 0.3, 0.55 or all of it at the start of a phrase
([how it chooses](../articulation.md#tonguing-under-auto)).

## Seed

The seed draws the noise of the breath and the slow wandering of the tone. A run draws
all its notes from one seed.

Fitted to recordings named in the [credits](../../CREDITS.md);
[how it is built](../dev/instruments/flute.md).
