# Concepts

Give chiff an instrument, a pitch in Hz and a length, and get the sound back as samples.
This page explains the rules that hold for every instrument.

```rust
use chiff::{Instrument, Micros, Note, Piano, Renderer, Sound};

let mut renderer = Renderer::new(48_000)?;
let piano = Instrument::Piano(Piano::default());
let note = Note::new(piano, 261.63, Micros::from_millis(500));
let sound = renderer.render(&Sound::Note(note))?;
// sound.samples: mono f32. The key is let go at sound.held, half a second in;
// its release follows.
```

To play a whole piece, give a [timeline](timeline.md) [tracks](tracks.md) of notes on MIDI
keys instead. It makes the same sounds, tunes and joins them, and mixes them while it
plays.

## Sounds

| `Sound` | What it is |
|---|---|
| `Note` | one note |
| `Chord` | notes at once as one gesture: a strum, a roll, keys struck together |
| `Hit` | one hit of the claves or the metronome, plain or accented |
| `Release` | the end of a note by itself, from where it is let go |

Notes one after another, [joined or started anew](articulation.md#how-notes-join), are a
[track](tracks.md). `Session::render` gives its samples in one call.

Each [instrument's page](instruments/README.md) says which of these it plays.
`Instrument::supports` answers the same at run time. Anything else is
[`Unsupported`](errors.md#unsupported).

A hit has no pitch and no length to choose. `Hit::length_of` gives how long it is.

A `Release` continues its note sample for sample. Use it to end a note you have held
longer than planned.

## Rendering

- A `Renderer` has one sample rate, from 8 000 to 192 000 Hz.
- Rendering takes `&mut self`, as the renderer reuses its buffers. Clone one for each
  thread.
- `render` returns the sound's `Samples`. `render_into` appends them to a buffer of yours,
  and leaves it alone on an error.
- A sound that breaks a rule gives an [error](errors.md) before anything is rendered.

### Whole sounds

A sound is rendered whole, before its first sample is played. For notes whose length you do
not know yet, there is [live playing](live.md).

### Loudness

| Sound | Level | Measured over |
|---|---|---|
| Note, chord | −16 LUFS | its loudest 400 ms |
| Hit | −30 LUFS; accented, 5 dB more on the claves, 3 on the metronome | the 400 ms from its start |
| Release | what its note has left | |

- No peak is above 0.89 (−1 dBFS).
- A sound has no dynamics of its own: apply your own gain. How strongly a note is played
  is its [emphasis](articulation.md#emphasis), which changes the tone alone. Only the
  bowed cello [phrases a melody](instruments/cello.md#phrasing) by itself.
- A chord is as loud as one note, however many notes it has.
- A short note is as loud as the start of a long one. So on instruments that build up
  slowly (clarinet, organ, voice, plain tone) short notes stay below −16 LUFS.
- A voice held for a minute can wander up to 1.7 dB above −16 LUFS.

## Pitch

A pitch is in Hz, never a note name or a MIDI number. It must be at least 1 Hz and below
the instrument's [highest pitch](instruments/README.md#highest-pitch); any other is
[`InvalidPitch`](errors.md#errors-of-a-sound).

Only the organ also reads which key is pressed, from `Note::key`
([keys](instruments/organ.md#keys); unstable).

## Time and length

Times are whole microseconds, `Micros`. A note and a chord are each at most 60 s
long. A length of `n` µs at rate `r` is `n × r ÷ 10^6` samples, rounded down.

### A note's length

A note's length is how long it is held: its key down, its string ringing, its breath
blown. Its release comes after that, so there are more samples than the length.
`Samples::held` is the sample where the note is let go. Start what comes next there.

| Instrument | Release after the length |
|---|---|
| Plain tone | 20 ms |
| Harp | 300 ms: a hand stops the strings |
| Guitar | 400 ms: a hand stops the strings, the body rings out |
| Piano | 300 ms, in the bass up to 406 ms; keys above D♯6 have no damper and fade out over 2 s |
| Harpsichord | 400 ms, in the bass up to 812 ms |
| Flute | 80 ms, the breath of a single note 150 ms |
| Clarinet | 60 ms |
| Cello | 600 ms: the string and the wood ring on; plucked 300 ms: a hand stops the string |
| Organ | 80 ms |
| Voice | 100 ms, a sung line 80 ms; with `VoiceBlend::Lead` or `Among` 50 ms more |

- Up to where it is let go, a note sounds the same however long it is held, but on two
  instruments: a voice slides a little less far onto the pitch of a short note
  ([`approach_for`](instruments/voice.md#onset) sets it), and a cellist shapes the whole
  bow by its length.
- A chord is let go as a whole.
- In a melody, a note before a rest and the last note have their release. The others
  [join the next](articulation.md#how-notes-join).
- A hit is not held. It sounds for as long as it sounds.

### When a note is heard

A note is not heard at its first sample: a finger first lies on the string, a pipe first
finds its tone. In a
[track](tracks.md#when-its-notes-are-heard) chiff sees to that: it begins each note so much
sooner that you hear it at the time you wrote. The first note then begins before 0. The
**lead-in** says how many samples:

| Lead-in of | Read | Put at your time |
|---|---|---|
| a [track rendered alone](tracks.md) | `Samples::lead_in` | the sample `lead_in`, not the first |
| a piece | [`Timeline::lead_in`](timeline.md#where-000-is) | nothing to do: all its parts are in time with each other |

A single note, chord or hit starts with its first sample. `Renderer::attack_point` gives the
moment it is heard, counted from there. To have it heard on the beat, start it that much
sooner:

```rust
use chiff::{Flute, Instrument, Micros, Note, Renderer};

let renderer = Renderer::new(48_000)?;
let note = Note::new(Instrument::Flute(Flute::default()), 440.0, Micros(500_000));
let start = beat.0 - renderer.attack_point(&note)?.0;
```

| Instrument | Heard after, about |
|---|---|
| Claves, metronome, harpsichord | 0 ms |
| Guitar | 2 ms with a pick, 9 ms with a finger |
| Piano | 4 to 7 ms |
| Plain tone | 8 ms |
| Harp | 16 to 20 ms, the lowest strings latest |
| Voice | 23 ms, with a seed other than 0 up to 40 ms more |
| Organ | 17 to 52 ms, by stops and pitch |
| Cello | 31 to 41 ms, short notes sooner; plucked 16 to 18 ms |
| Clarinet | 17 ms at the top to 147 ms in the bass |
| Flute | 45 to 145 ms |

- `Renderer::attack_points` gives one time for each note of a chord, its place in the strum
  or the roll included.
- `Hit::attack_point_of` is 0: a hit is heard at once.
- It is computed without rendering, to within some milliseconds of the sound: the moment
  the tone is within 10 dB of the level it builds up to.
- Struck and plucked notes start at a point. Blown, bowed and sung ones start within a
  stretch of time, and this is one moment in it.
- A voice may still slide onto its pitch then.

### Silence is a sound

A chord of no pitches gives silence of its length, a track of no events no samples.
You need no special case for them. Only an accent or offsets on a chord
of no pitches fail, as they name notes it does not have.

## Seeds and determinism

The seed varies what changes from one playing to the next: breath, noise, the unevenness
of a strum. Each [instrument's page](instruments/README.md) says what its seed does. The
default is 0. Two pitches with one seed still differ.

| Same input on | Gives |
|---|---|
| the same build and target | the same samples, bit for bit |
| another OS or CPU | samples within 2^-20 (−120 dBFS) |
| another version of chiff | perhaps another sound; only a voice's [personas](instruments/voice.md#what-a-seed-promises) keep their character |

If you store renders, put `revision(kind)` in their name. It goes up whenever a model's
output changes, and is 0 for a model that a build does not render.
