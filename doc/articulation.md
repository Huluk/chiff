# Articulation

How notes start, join and spread, and how strongly they are played. What else
[tracks](tracks.md) do with notes over time is on their own page.

```rust
use chiff::{Accent, Chord, Event, Flute, Guitar, Instrument, Join, Micros, Pitch, Sound};
use chiff::{Session, Style, Track, TrackNote};

let ms = Micros::from_millis;

// A flute: two notes slurred, a rest, a new note.
let note = |key, start, length| TrackNote::new(Pitch::Key(key), ms(start), ms(length));
let events = vec![
    Event::Note(note(74, 0, 300)),
    Event::Note(note(76, 300, 300).join(Join::Slur)),
    Event::Note(note(77, 800, 600)),
];
let flute = Instrument::Flute(Flute::default());
let phrase = Session::new(48_000)?.render(&Track::new(flute, Style::Melody, events))?;

// A guitar: a strummed chord with its top note brought out by 4 dB.
let chord = Sound::Chord(
    Chord::new(
        Instrument::Guitar(Guitar::default()),
        vec![196.0, 246.94, 293.66],
        ms(1_500),
    )
    .accent(Accent::new(2, 4.0)),
);
```

## Which instruments

| Instrument | Slurs | Tonguing | Chords | [Emphasis](#emphasis) |
|---|---|---|---|---|
| [Flute](instruments/flute.md), [clarinet](instruments/clarinet.md) | yes | yes | | yes |
| [Cello](instruments/cello.md), bowed | the bow stays on | the bow catches sooner | | |
| [Cello](instruments/cello.md#pizzicato), plucked | | | rolled | yes |
| [Voice](instruments/voice.md#lines) | glides | | | |
| [Organ](instruments/organ.md#touch) | none, its touch joins the notes | | struck together | |
| [Guitar](instruments/guitar.md) | [hammer-ons and pull-offs](instruments/guitar.md#hammer-ons-and-pull-offs) | | strummed | yes |
| [Piano](instruments/piano.md) | | | struck together | yes |
| [Harp](instruments/harp.md) | | | rolled | yes |
| [Harpsichord](instruments/harpsichord.md) | | | struck together | |
| Plain tone | | | | |

Anything else is [`Unsupported`](errors.md#unsupported).

## Onsets

`Onset` says how a note starts, alone (`Note::onset`) or in a
[track](#how-notes-join):

- `Natural`: the instrument's own attack.
- `Tongued { attack_fraction }`: a lighter attack that takes this fraction of the
  instrument's own time. Smaller is quicker; 1 is the same as `Natural`. It must be above
  0 and at most 1.

## How notes join

In a track, `TrackNote::join` says how a note follows the one before. A gap between two
notes is a rest.

| `Join` | The note |
|---|---|
| `Auto`, the default | is slurred or started anew by the [rule below](#slurs-and-attacks) |
| `Slur` | fades in as the one before fades out, without an attack |
| `Onset(onset)` | starts with this attack |

Which instrument takes which is in a [table](tracks.md#melody). A note before a rest, and the
last one, is let go at its end. Its [release](concepts.md#a-notes-length) sounds on into the
rest, at most until the next note starts.

### Slurs and attacks

In a melody of a flute, a clarinet or a cello `Auto` starts a note anew:

- as the first;
- after a rest, however short;
- where it repeats the pitch before;
- where both it and the note before last at least 120 ms (cello: 180 ms).

It slurs the others, so quick notes of different pitches flow together. The voice is
different: there `Auto` and `Slur` both glide to every new pitch, whatever the lengths.
A rest or `Onset(Natural)` starts a new line, and a repeated pitch gets a short dip. The guitar too: there
`Auto` never slurs.

A slur needs a note of another pitch [right before it](tracks.md#melody).

### Tonguing under `Auto`

Where `Auto` starts a note anew on a flute or a clarinet, it tongues it: the shorter the
note, the quicker. A note that follows another closely gets a quick tonguing, one that
starts a phrase may get the whole attack. The fractions are on the pages of the
[flute](instruments/flute.md#tonguing) and the
[clarinet](instruments/clarinet.md#tonguing).

## Chords

A chord is as loud as one note, however many it has. Its length runs from the start of its
first note. The pitches may be given in any order: they sound by pitch.

### Direction and spread

| `Direction` | Starts with | Guitar | Harp |
|---|---|---|---|
| `Rising`, the default | the lowest note | down-stroke | the usual roll |
| `Falling` | the highest note | up-stroke | the roll mirrored |

| `Spread` | Each note starts |
|---|---|
| `Natural`, the default | as the instrument plays it: the [guitar's strum](instruments/guitar.md#strums), the [harp's roll](instruments/harp.md#rolls) of about 35 ms a string; keys all at once |
| `Offsets(starts)` | at a time of yours, one per note in the order of `hz`, the smallest 0; the direction then has no effect |

- `Chord::natural_offsets` gives the starts `Natural` plays. Change them and pass them
  back as `Offsets`.
- Every note must start before the chord's length is over, else it is
  [`InvalidSpread`](errors.md#errors-of-a-sound). Leave room for the roll.
- In a track, [`TrackChord::on_beat`](tracks.md#rolled-chords) says which note of a roll is on
  the beat.
- Equal pitches sound in the order of `hz` in a rising chord, in reverse in a falling one.

### Accents

`Accent::new(index, boost_db)` makes the note `hz[index]` louder than the others, or softer
with a negative boost. The boost is at most 48 dB.

- The whole chord stays as loud as before; only the balance shifts.
- Notes of the same pitch get the boost too.
- An accent changes the level, not the tone. That is what emphasis does.

## Emphasis

`Note::emphasis` is how strongly a note is played, from −1 to 1:

| Value | The note sounds as played |
|---|---|
| −1 | pianissimo |
| 0, the default | mezzo-forte |
| 1 | fortissimo |

- It changes the tone and never the level. High [flute](instruments/flute.md#emphasis) notes
  also speak sooner or later with it. For a stressed note, add gain too;
  [`improvise::expression`](arranging.md#expression) sets both on a track.
- `Chord::emphasis` takes one value per note, in the order of `hz`; empty means 0 for all.
  A guitar strums a little faster the higher their mean.
- The [guitar](instruments/guitar.md#emphasis), the [harp](instruments/harp.md#emphasis),
  the [piano](instruments/piano.md#emphasis), the [flute](instruments/flute.md#emphasis) and the
  [clarinet](instruments/clarinet.md#emphasis) have it. It is to come for the voice. On the
  others a value other than 0 is
  [`Unsupported { .., Emphasis }`](errors.md#unsupported).
