# Cello

A cello, bowed or plucked. **New**: its sound will still change.

```rust
let bowed = Instrument::Cello(Cello::default().vibrato(0.7));
let plucked = Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato));
```

- **Plays**: bowed, notes and
  [tracks](../tracks.md#melody) of a melody (`Style::Melody`), of
  [two notes at once](#two-notes-at-once) (`Style::Harmony`) or of single notes.
  Plucked, [more](#pizzicato).
- **Length**: a bowed note is bowed for its length, then the string and the wood ring on for
  600 ms, also over a shorter rest at the end of a melody.

| Option | Values | Default |
|---|---|---|
| `technique` | `Bowed`, `Pizzicato` | `Bowed` |
| `vibrato` | a share of a cellist's usual one, 0 (straight) to 1; bowed notes only | 1 |

A vibrato outside 0 to 1 is [`InvalidVibrato`](../errors.md#errors-of-a-sound).

## Pizzicato

A track is bowed or plucked as a whole: for a piece that changes between the two, make a
track of each. Plucked, the cello plays

- notes, melodies, harmonies and [chords](../articulation.md#chords), rolled from the
  lowest string up, 20 ms from one to the next;
- [live](../live.md);
- softer or stronger plucks, by their [emphasis](../articulation.md#emphasis) from −1 to
  1: a strong one is brighter, not louder.

```rust
let note = Note::new(plucked, 98.0, Micros::from_millis(1200)).emphasis(0.5);
```

It has no slurs, no tonguing and no vibrato. A note dies away by itself, low ones within
seconds, those above C5 within a few tenths of one. At its end the
string is stopped, over 300 ms. From G♯5 up notes are up to 5 dB softer than
[note loudness](../concepts.md#loudness), as they are little more than a click.

No two plucks are alike: the seed says which one sounds. For a repeated note that sounds
different each time use [`Variation::PerSound`](../tracks.md#variation).

`Instrument::kind()` gives `InstrumentKind::PluckedCello`, which has a
revision of its own.

## Bowing

- A slurred note stays on its bow, and the finger moves to the new pitch.
- Any other note turns the bow.
- `Join::Auto` slurs a note where it or the one before is shorter than 180 ms.
- A tongued onset is a bow that catches the string sooner.
- In a rest of up to 300 ms the bow stays on the string: a dip, no silence.

The bow also turns

- in quick notes that would be slurred for longer than 2 s: on the one of the greatest
  [weight](../tracks.md#loudness-and-accents) from 1 s on, never on one with `Join::Slur`;
- once for an [ornament](../arranging.md#ornaments), whose notes stay on that bow. A cut,
  a strike or a roll on the bow of the note before does not turn it.

## Two notes at once

A drone under a tune, both on one cello:

```rust
let note = |key, start, length| {
    Event::Note(TrackNote::new(
        Pitch::Key(key),
        Micros::from_millis(start),
        Micros::from_millis(length),
    ))
};
let events = vec![
    note(50, 0, 2_400), // D3, held
    note(57, 0, 800),
    note(59, 800, 800),
    note(62, 1_600, 800),
];
let track = Track::new(cello, Style::Harmony(Lead::Highest), events);
```

A track is one cello with four strings and one bow.

- Each note lies on a string of its own, chosen for you, and a held note stays there.
- The bow turns for both strings at once. It follows what moves: a long drone is bowed
  anew with the tune's notes. A note held for no longer than 2 s keeps the moving
  ones on its bow.
- A string that the bow leaves rings on until it dies away or is needed again.
- The note that leads, the highest or the [line you give](../tracks.md#harmony), is as
  loud as alone, the other 6 dB softer and less emphasized: the bow leans to the lead.
- A note that lasts up to 100 ms into the next, as often in MIDI, ends where that
  starts.
- Open strings do not vibrate.

What one cello can hold:

| Notes | Reach |
|---|---|
| thirds to sevenths | all from E2 to E5, fewer below |
| octaves | C2, and from G2 up |
| whole tones | nearly all from C3 up |
| semitones, and more than an octave | only with an open string: C2, G2, D3 or A3 |
| two notes both below G2 | none, as both lie on the C string |
| three or four | [broken](#broken-chords), on neighbouring strings |

Anything else is an [`UnreachableChord`](../errors.md#unreachablechord), which names the
notes. Nothing is left out without a word. For more notes, add a second cello: another
track, with a seed of its own.

## Broken chords

Write a chord of three or four notes as one: notes that start together, or a chord event.

```rust
let chord = [36, 43, 52, 60].map(Pitch::Key).to_vec(); // C2 G2 E3 C4
let events = vec![Event::Chord(TrackChord::new(
    chord,
    Micros(0),
    Micros::from_millis(1_500),
))];
let track = Track::new(cello, Style::Harmony(Lead::Highest), events);
```

- The bow plays the lower strings first, 150 ms before the chord's time, then stays on the
  top two. Those are heard in time.
- The lower notes ring out as the bow leaves them, however long they are written.
- After another note the lower strings take up to half of the time since that started.
- All notes of the chord start together. A third note over two held ones is refused.
- The hand reaches each note on a string of its own: open chords in wide steps, not close
  triads such as C3 E3 G3.

## Phrasing

A melody of more than one bow, and a harmony by what moves in it, is phrased by its notes alone, a melody with
ornaments as without; there is no option to it. The gains and weights of a track come on
top, and [`improvise::expression`](../arranging.md#expression) adds no phrases of its own.

- A phrase of about 6 s ends where a long note, a leap or a rest sets it apart. It grows
  to its highest note in its later part, then falls.
- Each note grows into the next. The last of a phrase starts soft and fades.
- Notes parted by rests, and short ones that repeat their pitch, fade each by itself.

So the notes are not all equally loud: most lie below
[note loudness](../concepts.md#loudness), some up to 3 dB above.

## Vibrato

At 1 it swings around 15 cents each way on the lowest notes and 22 from A4 up, at around
5.6 Hz, no swing quite like the next. The open C string does not swing, nor any open
string under [two notes](#two-notes-at-once).

Fitted to recordings named in the [credits](../../CREDITS.md);
[how it is built](../dev/instruments/cello.md).
