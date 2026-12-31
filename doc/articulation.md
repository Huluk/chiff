# Articulation

How the notes of one sound start, join and spread, and how strongly they are played. How
separate notes over time do is in [tracks](tracks.md).

```rust
use chiff::{Accent, Chord, Flute, Guitar, Instrument, Join, Micros, Run, Sound, Step};

let ms = Micros::from_millis;

// A flute: two notes slurred, a rest, a new note.
let run = Sound::Run(Run::new(
    Instrument::Flute(Flute::default()),
    vec![
        Step::note(587.33, ms(300)),
        Step::joined(659.26, ms(300), Join::Slur),
        Step::rest(ms(200)),
        Step::note(698.46, ms(600)),
    ],
));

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

| Instrument | Runs | Slurs | Tonguing | Chords | [Emphasis](#emphasis) |
|---|---|---|---|---|---|
| [Flute](instruments/flute.md), [clarinet](instruments/clarinet.md) | yes | yes | yes | | yes, but in runs |
| [Cello](instruments/cello.md) | yes | the bow stays on | the bow catches sooner | | |
| [Voice](instruments/voice.md#runs) | yes | glides | | | |
| [Organ](instruments/organ.md#runs) | yes, joined by its touch | | | struck together | |
| [Guitar](instruments/guitar.md) | yes, each note plucked | [hammer-ons and pull-offs](instruments/guitar.md#hammer-ons-and-pull-offs) | | strummed | yes, but in runs |
| [Piano](instruments/piano.md) | | | | struck together | yes |
| [Harp](instruments/harp.md) | | | | rolled | yes |
| [Harpsichord](instruments/harpsichord.md) | | | | struck together | |
| Plain tone | | | | | |

Anything else is [`Unsupported`](errors.md#unsupported).

## Onsets

`Onset` says how a note starts, alone (`Note::onset`) or in a run:

- `Natural`: the instrument's own attack.
- `Tongued { attack_fraction }`: a lighter attack that takes this fraction of the
  instrument's own time. Smaller is quicker; 1 is the same as `Natural`. It must be above
  0 and at most 1.

## Steps of a run

A run is a list of steps, `Step::note`, `Step::joined` or `Step::rest`. A note sounds
until the next step starts; the only gaps are rests. `Join` says how a note follows the
step before:

| `Join` | The note |
|---|---|
| `Auto`, the default | is slurred or started anew by the [rule below](#slurs-and-attacks) |
| `Slur` | fades in as the one before fades out, without an attack |
| `Onset(onset)` | starts with this attack |

A note before a rest, and the last one, is let go at its end. Its
[release](concepts.md#a-notes-length) sounds on into the rest, at most until the next note
starts.

### Slurs and attacks

`Auto` starts a note anew:

- as the first of the run;
- after a rest, however short;
- where it repeats the pitch before;
- where both it and the note before last at least 120 ms (cello: 180 ms).

It slurs the others, so quick notes of different pitches flow together. The voice is
different: there `Auto` and `Slur` both glide to every new pitch, whatever the lengths.
A rest, a repeated pitch or `Onset(Natural)` starts a new line. The guitar too: there
`Auto` never slurs.

A slur needs a note of another pitch right before it. Onto the same pitch, after a rest or
on the first note it is [`Unsupported { .., Slur }`](errors.md#unsupported).

### When its notes are heard

Each note of a run is [heard](concepts.md#when-a-note-is-heard) at its written time:

- It begins as much sooner as it takes to be heard. The note or the rest before it is
  shorter by that.
- A slurred note changes pitch at its written time.
- The first note begins before the time of the run starts, by `Samples::lead_in` samples.
- A note too short to be heard in its time may come a little late.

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
- The steps of a run take none.
- The [guitar](instruments/guitar.md#emphasis), the [harp](instruments/harp.md#emphasis),
  the [piano](instruments/piano.md#emphasis), the [flute](instruments/flute.md#emphasis) and the
  [clarinet](instruments/clarinet.md#emphasis) have it. It is to come for the voice. On the
  others a value other than 0 is
  [`Unsupported { .., Emphasis }`](errors.md#unsupported).
