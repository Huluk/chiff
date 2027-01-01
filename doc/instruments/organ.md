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

- **Plays**: notes, [chords](../articulation.md#chords), melodies and harmonies. No tonguing or slurs.
- **Length**: a key is held for its length, then the pipes close over 80 ms.

| Option | Values | Default |
|---|---|---|
| `registration` | the stops drawn | `Registration::LIGHT` |
| `touch` | `Legato`, `Detached`, `Articulated` | `Legato` |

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

The swell box makes the organ quieter and duller without changing its stops. Each note and
chord says how far it is open:

```rust
let echo = Note::new(organ, 440.0, Micros(500_000)).swell(Swell::percent(25));
```

In a [track](../tracks.md) too, so that a phrase can be answered by its echo or grow louder
from note to note:

```rust
let note = |key, start| TrackNote::new(Pitch::Key(key), ms(start), ms(400));
let events = vec![
    Event::Note(note(67, 0)),
    Event::Note(note(64, 400)),
    Event::Note(note(67, 800).swell(Swell::percent(25))),
    Event::Note(note(64, 1_200).swell(Swell::percent(25))),
];
```

| Shutters | Bass, 125 Hz | From 1 kHz up |
|---|---|---|
| `Swell::OPEN`, 100 % | as without a box | as without a box |
| `Swell::percent(50)` | 3 dB quieter | 6 dB quieter |
| `Swell::CLOSED`, 0 % | 6 dB quieter | 13 dB quieter |

- All stops stand in the box.
- It stays where it is for the whole of a note. A held note cannot grow louder or softer, and
  notes that sound together may have different openings, as on two manuals.
- A key that two chords of a [harmony](../tracks.md#harmony) share is held through both only
  where they have the same opening. Else it is struck again.
- On any other instrument it is [`Unsupported { .., Swell }`](../errors.md#unsupported).
- [Playing live](../live.md), the box is always open.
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

## Touch

How long a note of a [track](../tracks.md) is held is the touch's:

| Touch | A note is held |
|---|---|
| `Legato` | 80 ms into the next |
| `Detached` | for 0.8 of its length |
| `Articulated` | as legato, weak beats shorter |

The notes of an [ornament](../arranging.md#playing) are legato in every touch.

A repeated note stops before the repeat, by half its length or by the most common note
length of the melody, whichever is shorter.

In a melody a downbeat (`TrackNote::weight` of 1) starts up to 30 ms late, and `Track::sections` say where the metre changes.

## Seed

The seed varies what changes from one key press to the next: how the pipes waver and
the noise of their wind.

[How it is built](../dev/instruments/organ.md), and
[the credits](../../crates/chiff-organ/CREDITS.md) of its data.
