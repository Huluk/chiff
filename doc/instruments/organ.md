# Organ

A pipe organ of eleven stops. Its measured stops come in a package of their own,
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
| `swell` | [how far the swell box is open](#swell-box) | `Swell::OPEN` |

## Stops

Bourdon 16′, Gedackt 8′, Principal 8′, Flute 4′, Octave 4′, Quint 2⅔′, Superoctave 2′,
Mixture IV, Trumpet 8′, Oboe 8′ and Krummhorn 8′ (`OrganStop::ALL`).

| Preset | Stops |
|---|---|
| `SOFT` | Gedackt 8′ |
| `LIGHT` | Principal 8′, Octave 4′ |
| `BRIGHT` | `LIGHT`, the Quint and the Superoctave |
| `PLENUM` | `BRIGHT` and the Mixture |
| `TRUMPET` | Trumpet 8′ |
| `OBOE` | Oboe 8′ |
| `FLUTES` | Gedackt 8′, Flute 4′ |
| `FULL` | `PLENUM` and the Bourdon |
| `KRUMMHORN` | Krummhorn 8′ |

The Bourdon 16′ sounds an octave below the key. Draw it with an 8′ stop, for depth:

```rust
let deep = Registration::LIGHT.with(OrganStop::Bourdon16);
```

The Krummhorn 8′ is thin and nasal, a voice for a melody over softer stops.

`Registration::new(&[..])` draws any others. None at all is
[`InvalidRegistration`](../errors.md#errors-of-a-sound).

## Swell box

The swell box makes the organ quieter and duller without changing its stops:

```rust
let echo = Organ::default().swell(Swell::percent(25));
```

| Shutters | Bass, 125 Hz | From 1 kHz up |
|---|---|---|
| `Swell::OPEN`, 100 % | as without a box | as without a box |
| `Swell::percent(50)` | 3 dB quieter | 6 dB quieter |
| `Swell::CLOSED`, 0 % | 6 dB quieter | 13 dB quieter |

- All stops stand in the box.
- It stays where it is for a whole sound or track. For a passage at another opening, use
  another track.
- An organ takes no [emphasis](../articulation.md#emphasis): a pipe sounds the same however
  hard its key is struck.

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

The seed varies what changes from one key press to the next: how the pipes waver and
the noise of their wind. A run draws all its notes from one seed.

[How it is built](../dev/instruments/organ.md), and
[the credits](../../crates/chiff-organ/CREDITS.md) of its data.
