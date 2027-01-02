# Tracks

A track is what one performer plays: notes with a start and a length, on one
instrument, in one style. chiff works out how each note joins the next, how it
ends and how loud it is beside the others. [The timeline](timeline.md) then
renders the tracks of a piece and mixes them.

```rust
use chiff::{Event, Harp, Instrument, Micros, Part, Pitch, Session, Style, Timeline};
use chiff::{Track, TrackNote};

// C4, D4 and C4 again, 400 ms each, on the harp.
let notes = [(60, 0), (62, 500), (60, 1_000)].map(|(key, start)| {
    let (start, length) = (Micros::from_millis(start), Micros::from_millis(400));
    Event::Note(TrackNote::new(Pitch::Key(key), start, length))
});
let track = Track::new(Instrument::Harp(Harp::default()), Style::Melody, notes.into());

let session = Session::new(48_000)?; // 48 kHz, A4 = 440 Hz, equal temperament
let mut timeline = Timeline::new(48_000)?;
timeline.add(Part::track(&session, &track)?)?;
```

For a single track you need no timeline. `Session::render` gives its samples in one
call:

```rust
let sound = session.render(&track)?;
// The track's 0:00 is at sound.samples[sound.lead_in].
```

Times are whole microseconds from the start of the track. Events may stand in
any order. A track that breaks a rule is refused with an
[error](errors.md#errors-of-a-track) that names the event.

## Sessions and tuning

A `Session` holds the sample rate, A4 (440 Hz by default, 220 to 880 Hz) and the
tuning. Give one session to every track of a piece. The tunings:

- `TuningTable::equal()`: equal temperament, the default.
- `TuningTable::twelve(offsets)`: twelve offsets in cents from equal
  temperament, C to B, the same in every octave.
- `TuningTable::scala(scl, kbm)`: a Scala scale and, if given, a keyboard map,
  both as text. Without a map, degree 0 sounds on key 60. A scale of 12 notes is
  then tuned so that key 69 is A4, any other so that key 60 is the C4 of equal
  temperament. With a map, its reference key sounds at its own Hz, whatever A4 is; an octave
  degree of 0 means the scale's size, and a key it leaves out is an
  [`InvalidKey`](errors.md#errors-of-a-track).

The instrument is tuned with its notes. The open strings of a guitar and a cello follow
A4, or the keyboard map where that sets the pitch, so that an open chord stays open at
415 Hz. The strings of a piano that ring along with the pedal down follow the whole
tuning, key by key. A sound rendered without a session has them in equal temperament at
440 Hz.

`Pitch::Key(60)` is a MIDI key, tuned by the session. `Pitch::Exact` is a key and
cents off equal temperament, whatever the tuning.

## Styles

| Style | For | Instruments |
|---|---|---|
| `Style::Melody` | one note after another | all with a pitch |
| `Style::Harmony(lead)` | several notes at once: chords, voices, two hands | the same but the voice |
| `Style::Strums` | chords as strokes; a note is a stroke of one string | harp, guitar |
| `Style::Single` | one note or chord on its own | all with a pitch |
| `Style::Hits` | hits, plain or accented | claves, metronome |

Any other pairing is [`Unsupported`](errors.md#unsupported).

### Melody

Notes may not overlap, and chords are refused (`InvalidEvent`); use a harmony for
those. A gap between notes is a rest. How a note goes on into the next is the
instrument's:

- **Flute and clarinet** slur the quick notes and tongue the others
  ([how `Auto` chooses](articulation.md#slurs-and-attacks)).
  `Join::Onset` sets the attack of a note yourself, `Join::Slur` slurs a long one.
- **Cello**, bowed, slurs or [turns its bow](instruments/cello.md#bowing), and
  [phrases](instruments/cello.md#phrasing) the whole melody by itself. `Join::Onset`
  turns the bow on a note yourself, `Join::Slur` keeps a long one on the bow.
- **Voice**: one singer a track, in legato lines. A rest, a repeated pitch or
  `Join::Onset(Onset::Natural)` starts a new line, and with `Join::Slur` as with `Auto`
  the voice glides to the note. `TrackNote::phone` is what is
  sung on a note, else the voice's own phone. For a choir add a track for each
  singer, with a persona and a seed of its own
  ([blend](instruments/voice.md#blend)).
- **Organ**: `OrganTouch::Legato` holds a note 80 ms into the next, `Detached`
  for 0.8 of its length, and `Articulated` holds weak beats short. A repeated
  note is let go before the repeat ([touch](instruments/organ.md#touch)).
- **Guitar**: every note is plucked, but one with `Join::Slur` is
  [hammered on or pulled off](instruments/guitar.md#hammer-ons-and-pull-offs), here and in a
  harmony.
- **Piano, harpsichord, guitar**: a repeated note is let go shortly before the
  repeat. **On the harp** the string rings on into its next pluck.

A note with `Join::Slur` needs one of another pitch that ends where it starts, or up to
15 ms before; else it is [`Unsupported { .., Slur }`](errors.md#unsupported). Two long notes
slurred on a flute:

```rust
use chiff::{Event, Join, Micros, Pitch, TrackNote};

let note = |key, start| {
    TrackNote::new(Pitch::Key(key), Micros::from_millis(start), Micros::from_millis(500))
};
let events = vec![
    Event::Note(note(76, 0)),
    Event::Note(note(79, 500).join(Join::Slur)),
];
```

| Instrument | Joins in a melody |
| --- | --- |
| flute, clarinet, bowed cello | all |
| guitar, voice | `Auto`, `Slur`, `Onset(Onset::Natural)` |
| organ | `Auto`, `Onset(Onset::Natural)` |
| others | `Auto` |

In the other styles only the guitar and the bowed cello slur, in a harmony.

### Harmony

Notes may overlap and start together. Notes that start within 30 ms of the one
before are a chord. `Lead` says what stands out in it:

- `Lead::Highest`: its highest note.
- `Lead::Given(notes)`: the line you give, else the highest note.
- `Lead::None`: nothing. For an accompaniment.
- `Lead::Equal`: every note keeps the level you gave it. For notes that bring
  their own balance, as from
  [a recorded MIDI file](../crates/chiff-midi/README.md#played-or-written).

Notes under a lead are 9 to 15 dB softer than it, the softer the more there are.
On the bowed cello the other string is 6 dB softer, and its bow swells and bites less.

A bowed track is one cello, which holds
[two notes at once](instruments/cello.md#two-notes-at-once) and
[breaks chords](instruments/cello.md#broken-chords) of three and four. A chord it cannot reach is
an [`UnreachableChord`](errors.md#unreachablechord). For more notes add a track for each
cellist, with a seed of its own.

`TrackNote::hand` says which hand plays a note, `Hand::Upper` by default; each
hand is balanced by itself (not on the bowed cello). Where a track does not say, `split_hands(track)`
[guesses it](arranging.md#hands).

A chord event is its notes, one by one. An accent, a falling direction, offsets
or another `on_beat` than the default on it are `Unsupported` here; use `Style::Strums`.

If the notes are played faster or slower than written, set `Track::tempo_factor`
(2 for twice as fast): chords and gaps are told apart in written time.

### Single and strums

A chord sounds as `Sound::Chord` does, as loud as one note, where the instrument
[has chords](articulation.md#chords). In `Style::Single` the plain tone, the flute
and the clarinet play it as notes struck together, each as loud as alone.

On the harp a stroke ends at its written end; strokes that overlap add up. On the guitar
each string rings until it is struck again or its stroke ends. So write a stroke as long as the left
hand holds the chord, up to the next chord: the bass then rings on under strokes across the
upper strings. End every stroke where the next starts to stop all strings each time.

### Hits

A `TrackHit` sounds whole, over the next. Hits come at
[hit loudness](concepts.md#loudness); set them against the notes by the track's
gain.

## When its notes are heard

Write notes where they should be heard. chiff begins each so much sooner that it
[is](concepts.md#when-a-note-is-heard), however long the instrument takes to speak. Tracks
of all instruments are in time with each other in a [timeline](timeline.md#where-000-is).

- A slurred note changes pitch at its written time.
- Before a note that begins sooner, the note before ends sooner.
- What a player does late on purpose stays late: accents of the harpsichord and the organ,
  [rubato](arranging.md#rubato).
- The first notes may begin before the track's 0, by some milliseconds or, as with a flute,
  up to 150. The timeline counts that in.
- `Style::Hits` changes nothing: a hit is heard at once.

### Rolled chords

The notes of a rolled or strummed chord are heard one after another. `TrackChord::on_beat`
says which of them is heard at the chord's time:

```rust
let roll = TrackChord::new(pitches, start, length).on_beat(OnBeat::First);
```

| `OnBeat` | On the beat | A rising roll | A falling roll |
|---|---|---|---|
| `Highest`, the default | the highest note, which often has the melody | ends on it | starts on it |
| `First` | the note that sounds first | starts on it | starts on it |
| `Last` | the note that sounds last | ends on it | ends on it |

- With `Spread::Offsets` your times count as they are: the note at offset 0 is heard at the
  chord's time, and `on_beat` has no effect.
- In `Style::Harmony` chords are not rolled. There any other than `Highest` is
  `Unsupported`.

## Loudness and accents

Every note sounds as loud as the next until you say otherwise:

- `gain_db`, of an event and of the track: at most 48 dB.
- `weight`, 0 to 1: the place of a note in the bar. In a melody and a harmony it
  accents the note: +2 dB at 1 (a downbeat), +0.85 dB at 0.5, 0 dB at 0.3 (a
  beat), −1.5 dB at 0.15, down to −2 dB. The harpsichord and the organ accent by time:
  - On the harpsichord a downbeat comes up to 60 ms late, all notes that start together
    by the same time, and weak beats are held short. The loudness changes by half as many
    dB, from +1 to −1.
  - On the organ a downbeat comes up to 30 ms late in a melody, and weak beats are held short
    with `OrganTouch::Articulated`. The loudness stays.

  The voice reads
  no weight, and a note without one is not accented.
- `emphasis`, −1 to 1: how strongly a note is played, heard in its timbre alone
  ([emphasis](articulation.md#emphasis)). Only the piano, the guitar, the harp,
  the flute and the clarinet have it.
- `palm_mute`: a note or a chord of the guitar with the
  [palm on the strings](instruments/guitar.md#palm-mutes), short, dull and softer.
- `swell`: how far the organ's [swell box](instruments/organ.md#swell-box) is open for a note
  or a chord.
- [`improvise::expression`](arranging.md#expression) sets gains and emphases as a
  player might, [`improvise::unevenness`](arranging.md#unevenness) those of the notes
  within a chord, and times that are not quite even.

`Track::sections` are the times where an organ's music changes its metre: how
soon a repeated note is let go is counted anew from each.

## How notes end

A written length is how long a note is held. Its release comes after it, as
[everywhere in chiff](concepts.md#a-notes-length), so a track sounds on past its
last note. `Part::held` is where that note is let go: start a repeat of the piece
there. `Part::samples` is where the last sound is over.

`Track::note_end` chooses:

- `NoteEnd::Release`, the default: each note is let go at its end and its release
  follows. A new stroke on a key ends the note before it; a harp's string rings on
  into its next pluck.
- `NoteEnd::Fade`: each note fades out within its length instead. On the piano,
  the harp, the harpsichord, the guitar and the plucked cello a melody's notes then overlap by 60 ms
  and ring on through rests. The bowed cello rings on through them too; only its last note
  fades out.

`Track::fade_out_at` fades the whole track out over the 2 s from there.

## The piano's pedal

`Track::pedal` says how far down the sustaining pedal is from each time on. Here it is
changed at 2 s, with the harmony, and comes up at 4 s:

```rust
let track = track.pedal(vec![
    (ms(0), PianoPedal::DOWN),
    (ms(2000), PianoPedal::UP),
    (ms(2000), PianoPedal::DOWN),
    (ms(4000), PianoPedal::UP),
]);
```

- Before the first time it is up. Left down, it comes up where the last key does.
- The times may come in any order. At one and the same time the order given counts.
- A note let go while the pedal is down sounds on to where it comes up, or to the
  next stroke of its key.
- A note whose written end is where the pedal goes down is let go before it.
- `PianoPedal::percent(50)` is the [half pedal](instruments/piano.md#pedal). A note let go
  under it goes on, softer, until the pedal comes up by half or more. It needs
  `NoteEnd::Release`, the default.
- On other instruments it changes nothing.


## Variation

By default all notes have the track's seed, so a pitch repeated sounds alike.
`Variation::PerSound` gives each note a seed of its own, drawn from the track's
seed, its start and its pitches: no two plucks are the same, and a note added
elsewhere changes no other.
