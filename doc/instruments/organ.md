# Organ

A pipe organ of eight stops. Its measured stops come in a package of their own,
[`chiff-organ`](../../crates/chiff-organ/README.md) (data CC BY-SA 4.0: using it means
crediting the sources):

```rust
let mut renderer = Renderer::new(48_000)?.with_data(chiff_organ::data());
let organ = Instrument::Organ(Organ::default().registration(Registration::PLENUM));
```

Without the package every organ sound is [`MissingData`](../errors.md#errors-of-a-sound). A
session takes it by `Session::with_data`.

- **Plays**: notes, [chords](../articulation.md#chords), [runs](#runs), melodies and
  harmonies. No tonguing or slurs.
- **Length**: a key is held for its length, then the pipes close over 80 ms.

| Option | Values | Default |
|---|---|---|
| `registration` | the stops drawn | `Registration::LIGHT` |
| `touch` | `Legato`, `Detached`, `Articulated` | `Legato` |

## Stops

Gedackt 8′, Principal 8′, Octave 4′, Quint 2⅔′, Superoctave 2′, Mixture IV, Trumpet 8′
and Oboe 8′ (`OrganStop::ALL`).

| Preset | Stops |
|---|---|
| `SOFT` | Gedackt 8′ |
| `LIGHT` | Principal 8′, Octave 4′ |
| `BRIGHT` | `LIGHT`, the Quint and the Superoctave |
| `PLENUM` | `BRIGHT` and the Mixture |
| `TRUMPET` | Trumpet 8′ |
| `OBOE` | Oboe 8′ |

`Registration::new(&[..])` draws any others. None at all is
[`InvalidRegistration`](../errors.md#errors-of-a-sound).

## Compass

The keys go from F1 to C7 (`Organ::COMPASS`). A pitch outside sounds at its own pitch
with the pipes of the last key. High up some ranks break back an octave, as on an organ.
A pitch so high that no drawn rank can sound it is
[`InvalidPitch`](../errors.md#errors-of-a-sound).

## Keys

**Unstable.** `Note::key` names the key a note is played on, where that is not the
nearest to its pitch at A4 = 440 Hz: at A4 = 415 Hz, say. The key decides where the ranks
break back and how loud the reeds are; the pitch decides all else. A track sets it by
itself. A `Sound::Chord` takes no keys.

## Runs

How long a note is held is the touch's:

| Touch | A note is held |
|---|---|
| `Legato` | 80 ms into the next |
| `Detached` | for 0.8 of its length |
| `Articulated` | as legato, weak beats shorter; in [tracks](#tracks) alone, a run is `Unsupported` |

The notes of an [ornament](../arranging.md#playing) are legato in every touch.

A repeated note stops before the repeat, by half its length or by the most common note
length of the run, whichever is shorter.

## Tracks

A melody follows the rules of the runs. A downbeat (`TrackNote::weight` of 1) starts up
to 30 ms late, and `Track::sections` say where the metre changes.

## Seed

The seed varies what changes from one key press to the next: the waver of each rank and
the noise of the pipes. A run draws all its notes from one seed.

[How it is built](../dev/instruments/organ.md), and
[the credits](../../crates/chiff-organ/CREDITS.md) of its data.
