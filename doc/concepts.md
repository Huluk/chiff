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
  (`Hit::length_of`).
- `Release`: what sounds of a note from its length on, when it is let go
  there: strings damped, jacks or an action falling back, a breath or
  pipes stopping. It is the end of the `Note` by itself, sample for
  sample, and goes on from where the same note, held longer, stands
  ([a note's length](#a-notes-length)).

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

Every model sets its sound to a loudness measured over its loudest 400 ms,
so a sound is rendered whole before its first sample is played. A live note-on/note-off mode would need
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

A short note is as loud as the start of the same note held for longer, so
that how long it is held never changes how it begins. On an instrument
that builds up slowly it so stays below −16 LUFS: the clarinet, the organ,
the voice and the plain tone take their level from 1.5 s of the note, the
others from 580 ms. What a note does later does not change its level
either: a voice held for a minute wanders up to 1.7 dB above −16 LUFS, its
peak still at most 0.89.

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

One rule holds for every instrument that holds a note:

- A note's length is how long it is held: its key down, its string left
  to ring, its breath blown. Its release always comes after that, never
  out of it, so the samples are longer than the length.
- Up to where it is let go a note sounds the same however long it is held,
  its level too. Two small exceptions: the organ's wind noise differs, 50 dB
  below full scale, and a voice slides onto the pitch of a short note by
  less ([`approach_for`](instruments/voice.md#onset) sets it).
- Only the next sound from the same source cuts a release short: the same
  key or string struck again, or the next note of one player's line.

`Samples::held` is the sample where the sound is let go, the length in
samples; what comes next in time starts there. A caller with room for
the length alone takes `Samples::cut()`, which drops the release and fades
out over the last 20 ms before it; what a release sounds like by itself is
`Sound::Release`. A chord is let go as a whole. In a run a note before a
rest and the last one have their release, the others join the next as
[articulation](articulation.md#steps-of-a-run) says.

| Instrument | Its release after the length |
|---|---|
| Plain tone | 20 ms, a raised-cosine fade |
| Harp | 300 ms: a hand stops the strings |
| Guitar | 400 ms: a hand stops the strings, the body rings out |
| Piano | 300 ms, in the bass up to 406 ms: the dampers fall; keys above D♯6 have none and fade out over 2 s |
| Harpsichord | 400 ms, in the bass up to 812 ms: the jacks fall back and damp the strings |
| Clarinet | 60 ms, its breath too |
| Organ | 80 ms: the pipes close |
| Voice | 100 ms, a sung line 80 ms; among others (`VoiceBlend::Lead`, `Among`) its room rings 50 ms longer |
| Flute | 80 ms for the tone, 150 ms for the breath; in a run 80 ms for both |

The percussion is outside the rule: a hit is not held, it sounds for as
long as it sounds.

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
(`chiff-organ/data/`, and `chiff-organ/tests/planner.txt` made with it,
are CC BY-SA 4.0).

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
