# Concepts

What chiff renders and the rules every instrument keeps. The types named
here are documented one by one in the crate's rustdoc (`cargo doc
--open`); this page explains how they fit together.

## Two levels

| | Level 1: sounds | Level 2: tracks and timeline |
|---|---|---|
| Takes | an instrument configuration, Hz, length, seed; steps of a run or notes of a chord | performers, events in µs with MIDI keys, a tuning table, A4 |
| Gives | one sound at note loudness, f32, whole | the distinct sounds a track needs, each with an id; a mixer pulled block by block |
| State | a `Renderer` holds the sample rate, data references and work buffers | `Session` (sample rate, A4, tuning), immutable `Track`s, `Timeline` |
| Pages | this one | [the planner](planner.md), [the timeline](timeline.md) |

- *Level 1 first*: it holds the costly, instrument-specific synthesis,
  and each sound can be checked on its own. Level 2 holds the rules of
  when notes start and end, built on sounds that are right.
- *Runs at level 1*: a slurred wind note is shaped by the note before
  it, so a caller with pitches and lengths alone (a CLI, Python) can ask
  for a slurred phrase without level 2.
- Rejected: one note only at level 1 (slurs could not be asked for);
  level 2 only (a caller with Hz and lengths would need a tuning table
  and MIDI numbers for one sound); a whole song as a unit (it invites
  rendering a song ahead; level 2 renders only distinct sounds and mixes
  on demand).

## Sounds

A `Sound` is one of five:

- `Note`: one note, with its own attack or a tongued one.
- `Run`: notes one after another, each joined to the one before or
  started anew; flute, clarinet, organ and voice.
- `Chord`: notes at once as one gesture, as loud as one note: the
  guitar's strum, the harp's roll, keys of the piano, the harpsichord or
  the organ struck together.
- `Hit`: one hit of a percussion instrument (claves, metronome),
  plain or accented. It has no pitch and no length of its own choosing:
  it is rendered whole, as long as the instrument's hit
  (`Hit::length_of`). Not in the first version
  ([roadmap](roadmap.md#later-versions)).
- `Release`: what sounds of a note from its length on, when it is let go
  there: the harpsichord's or the piano's strings damped, the jacks or the
  action falling back. It goes
  on from the very sample the same note, held longer, stands at
  ([harpsichord](instruments/harpsichord.md#release),
  [piano](instruments/piano.md#release)).

How runs are joined, chords spread and notes played strongly or gently is
in [articulation](articulation.md). Each instrument's page in
[instruments](instruments/) says which of these it plays;
`Instrument::supports` answers the same at run time, and asking for
anything else is [`Unsupported`](errors.md#unsupported). One exception
for now: `supports(Capability::Phone)` is true for the voice, but a hum
(`Phone::Hum`) on a voice's step, or a vowel on a step of a voice that
hums, is `Unsupported` (voice, `Phone`).

## Rendering

A `Renderer` renders at one sample rate, 8 000 to 192 000 Hz. It holds
its work buffers, so rendering takes `&mut self`; clone one per thread
(the buffers are not copied). `render` returns the sound's `Samples`;
`render_into` appends them to a buffer of the caller's and leaves it as
it is on error. A sound is checked before anything is rendered; the
first rule it breaks is the [error](errors.md) returned.

### Whole sounds

Every model sets its sound to a loudness measured over the whole sound
and shapes its fades by its length, so a sound is rendered whole before
its first sample is played. A live note-on/note-off mode would need
another kind of model and is not offered.

### Loudness

Every sound comes at note loudness: −16 LUFS over its loudest 400 ms,
peak at most 0.89 (−1 dBFS), mono f32. A hit comes at hit loudness
instead: −30 LUFS over the 400 ms from its start (the hit, then
silence), an accented hit louder by its instrument's accent (claves
5 dB, metronome 3 dB), peak at most 0.89. Level 1 has no dynamics; the
caller applies its own gain. A chord's [accent](articulation.md#accents)
shifts the balance within the chord, not its loudness. A release comes at
the level its note has left, not at note loudness.

## Pitch

Pitches are Hz; a pitch is never given as a note name or a MIDI
number. Where a model's fitted values depend on the note (the flute's
blend of kinds, the strings' fitted curves), they are read at the Hz's place on an
equal-tempered axis with A4 = 440 Hz, fractions included. That axis
only indexes the fitted tables, so a sound depends on its Hz alone, but
for a note's optional key (`Note::key`, unstable), the written key
pressed, which only the organ reads ([keys](instruments/organ.md#keys)).

A pitch must be finite and at least 1 Hz. Each instrument has a pitch
from which it cannot render at a given sample rate, at most half the
sample rate ([the table](instruments/README.md#highest-pitch)); a
pitch at or above it is [`InvalidPitch`](errors.md#invalidpitch), never
a panic.

## Time and length

Times are whole microseconds (`Micros`), so sample positions do not
depend on rounding; a length of `n` µs at rate `r` is `n × r ÷ 10^6`
samples, truncated. A note, a chord and a run (all its steps
together) are each at most 60 s long.

### A note's length

A note's length is how long it is held: its key down, its string left
to ring, its breath blown. The sound rings past it by the instrument's
release where it has one, and the samples are longer by that tail. Only
the flute's breath and a voice's room among others have one; every
other instrument ends at the length, its sound faded out within it (what
follows a harpsichord's or a piano's note let go is a sound of its own,
`Sound::Release`):

| Instrument | At the end of its length |
|---|---|
| Plain tone | ends at the length: a 20 ms raised-cosine fade within it |
| Harp | ends at the length (one sample short where the count at half the rate is odd): the ringing strings faded over 80 ms within it |
| Guitar | ends at the length (one sample short where the count at half the rate is odd): the ringing strings faded over 80 ms within it |
| Piano | ends at the length (one sample short where the count at half the rate is odd): the ringing strings faded over 80 ms within it |
| Harpsichord | ends at the length (one sample short where the count at half the rate is odd): 80 ms fade within it |
| Clarinet | ends at the length: 60 ms fade within it, its breath too |
| Organ | ends at the length: the pipes' 60 ms release within it |
| Voice | ends at the length (up to 2 samples short: every even rate from 32 kHz loses 1 where the count at the full rate is odd, and a seed other than 0 can lose 1 more; 600 ms at 44.1 kHz, nonzero seed: 26458, not 26460): faded over 100 ms within it; a run ends at its length exactly, each legato line faded over 80 ms within it. Among others (`VoiceBlend::Lead`, `Among`), its room rings 50 ms past the length of a note or a run (not of a run of rests only), so its samples are 50 ms longer |
| Flute | the tone ends at the length, faded over 80 ms within it; its breath fades from there to 70 ms past the length, so its samples are 70 ms longer |

### Silence is a sound

A run of rests only and a chord of no pitches render silence of their
length, and a run of no steps silence of length 0 (no samples), so a
caller needs no case of its own for them. An accent or offsets on a
chord of no pitches still fail, as they name notes it does not have.

## Seeds and determinism

The seed varies a sound's random parts (breath, flutter, noise, strum
unevenness). They also depend on the pitch, so two pitches with one
seed still differ; a model without random parts ignores the seed (the
plain tone, the [harp](instruments/harp.md#seed), the metronome); the
piano's seed varies only the knock of its action
([piano](instruments/piano.md#seed)),
the harpsichord's only the thud of its key and jack
([harpsichord](instruments/harpsichord.md#seed)), the claves' only the
noise of the sticks ([claves](instruments/claves.md#seed)). The default
seed is 0.

- The same chiff build, target and input give the same samples, bit for
  bit.
- Across targets (another OS or CPU), within 2^-20 (−120 dBFS) at every
  sample, as libm may differ by an ulp.
- Across chiff versions nothing is promised but the character of a
  voice's [personas](instruments/voice.md#what-a-seed-promises).
  `revision(kind)` is raised whenever a model's output changes and
  belongs in the id of any clip a caller keeps; it is 0 for a model a
  build does not render.

Numbers are f64 for arithmetic and f32 at stated rounding points (each
sound's samples); no fused multiply-add; maps whose order reaches the
output keep insertion order. The library does no I/O, starts no threads
and keeps no global or lazy state.

## Measured data

Fitted numbers live where they are used. A model's few fitted curves (a
dozen points each) are `const` items in its source, each doc comment
naming the recordings it is fitted to. Large measured data (the organ's
stops) is a TSV under `crates/<crate>/data/` with shortest round-trip
decimal digits, headed by source, authors, licence, URL and the tool
that wrote it, which `build.rs` turns into `const` arrays; formulas stay
code. Every source has an entry in its crate's `CREDITS.md`, naming the
file it went into. Files are never read at run time.

Data published in a package of its own is passed in, never global: the
package (from the organ on, `chiff-organ`) exports its data as a value
of a type defined in `chiff`, which the caller hands to the renderer
through `Data` (`Renderer::with_data`). Asking for a sound whose data
is missing is [`MissingData`](errors.md#missingdata). `chiff` never
depends on a data package; the licence boundary is the package's folder
(`chiff-organ/data/` and its reference renders in
`chiff-organ/tests/fixtures.txt` and `planner.txt` are CC BY-SA
4.0).

## API conventions

- Every public type but `Micros` (a plain newtype whose field is the
  value) is `#[non_exhaustive]`: enums may gain variants, structs
  fields, so nothing is built by a struct literal outside chiff.
- Structs are built by a constructor taking what is required, with
  chained setters for the rest; their fields are public for reading.
- All derive `Debug`, `Clone`, `PartialEq`; the enums without fields
  also `Copy`, `Eq`, `Hash`.
- The instrument set is a closed public enum, `Instrument`; the models
  behind it, their filters and the random generator are internal.
- Versions are 0.x.
