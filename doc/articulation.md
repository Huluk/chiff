# Articulation

How notes start, join and spread at level 1: the steps of a run, slurs
and tonguing on the winds, and the strum, roll or stroke of a chord with
its accent. How notes of separate sounds overlap or repeat is the business
of level 2 ([roadmap](roadmap.md#level-2-tracks-and-timeline)).

## Which instruments

- **Runs** (`Sound::Run`), with slurs and tonguing: the
  [flute](instruments/flute.md) and the [clarinet](instruments/clarinet.md).
- **Runs** without slurs and tonguing, joined by the touch: the
  [organ](instruments/organ.md#runs).
- **Runs** as legato lines, with slurs, without tonguing: the
  [voice](instruments/voice.md#runs). `Auto` and `Slur` glide to another pitch;
  a rest, a repeated pitch or `Onset(Natural)` starts a new line.
- **Chords** (`Sound::Chord`): the [guitar](instruments/guitar.md)'s
  strum, the [harp](instruments/harp.md)'s roll, and keys struck together
  on the [piano](instruments/piano.md), the
  [harpsichord](instruments/harpsichord.md) and the
  [organ](instruments/organ.md). An instrument of one note at a time (the
  flute, the clarinet, the voice) plays none, nor does the plain tone.
- Every piano, harp, harpsichord, guitar, organ and plain-tone note starts
  with its own attack.

Anything else is [`Unsupported`](errors.md#unsupported).

## Onsets

`Onset` says how a note starts:

- `Natural`: the instrument's own attack, as an isolated note starts.
- `Tongued { attack_fraction }`: a tongued, lighter attack (flute,
  clarinet). It rises in this fraction of the instrument's own attack
  time, 0 < fraction ≤ 1; smaller is quicker, 1 is the same as
  `Natural`. The fraction is the quantity the models use and the one
  measured. Outside (0, 1] it is
  [`InvalidOnset`](errors.md#invalidonset).

A single `Note` takes an onset too.

## Steps of a run

A run is a list of steps, each a note (`Step::note`, `Step::joined`)
or a rest (`Step::rest`). A note sounds from its start to the next
step's start; gaps exist only as rests. A run ends at its last note, as
long as its steps together, with no tail after it: the flute's breath
tail belongs to a single note. A voice among others (`Lead`, `Among`)
is the exception: its room rings 50 ms after the last note
([blend](instruments/voice.md#blend)). Each note says how it joins the
step before (`Join`):

- `Auto`: chosen by the rule below from the pitches, lengths and rests;
  the default.
- `Slur`: no new attack; the note crossfades from the one right before.
- `Onset(onset)`: a new attack of this kind.

So every step says whether it starts with a new attack or joins the one
before without one; by default the run's pitches, lengths and rests
decide.

### Slurs and attacks

| | Attack (`Onset`) | No attack (`Slur`) |
|---|---|---|
| What it sounds like | the note speaks anew; tongued, it rises quicker and lighter than an isolated note | the note before fades out as this one fades in, crossfades fitted per register, at most 0.4 of either note |
| `Join::Auto` chooses it | the first note; after a rest, however short; a repeated pitch; where neither note is shorter than 120 ms | another pitch, no rest between, and one of the two notes shorter than 120 ms |

The voice differs: `Auto` always glides to a note of another pitch with
no rest between, whatever the notes' lengths, and `Slur` glides as
`Auto` does; a new line starts on the first note, after a rest, on a
repeated pitch and on `Onset(Natural)`
([voice](instruments/voice.md#runs)).

A slur needs a note right before it of another pitch: a slur onto the
same pitch, after a rest or on the first note is
[`Unsupported { .., Slur }`](errors.md#unsupported). An explicit
`Slur` or `Onset(..)` on a step overrides `Auto`.

### Tonguing under `Auto`

Where `Auto` chooses an attack, it tongues it, with a fraction chosen
by where the note stands:

- following another note closely (no rest between, and not slurred):
  0.3 or 0.45 of the flute's own attack time; the clarinet's 0.4;
- starting a phrase (the first note, or after a rest, however short):
  0.3, 0.55 or the whole of the flute's; the clarinet's 0.4, 0.63 or 1.

Of these, it takes the one nearest half the note's length divided by
the attack time, on a log scale.

## Chords

A chord is notes at once as one gesture, at note loudness as a whole: as
loud as one note, however many it has. Its length runs from the first
note's start. On the piano, the harpsichord and the organ it is its notes
as each sounds alone, mixed and levelled together.

### Pitch order

`hz` may be given in any order: the notes sound by pitch. Equal pitches
sound in their order in `hz` in a rising roll, in reverse in a falling
one. The accent's index and the offsets of `Spread::Offsets` name notes
by their place in `hz` as given and travel with their pitch.

### Direction and spread

`Direction` is the order `Spread::Natural` sounds the notes in, by
pitch, on guitar and harp alike: `Rising` from the lowest note (the
guitar's down-stroke, the harp's usual roll), `Falling` from the
highest (an up-stroke; on the harp, the rising roll's timing mirrored).
Under `Spread::Offsets` it has no effect.

`Spread` says when each note starts:

- `Natural`, the default: the instrument's own timing for the
  direction. The guitar's strokes with a pick are fitted to
  recordings, those with the thumb a guess
  ([guitar](instruments/guitar.md#strums)). The harp's roll is a guess,
  as no recording of rolled chords is at hand to measure: about 35 ms a
  string, each string a few ms early or late by its place, the falling
  roll the rising one mirrored ([harp](instruments/harp.md#rolls)). The
  keys of the piano, the harpsichord and the organ are struck at once, in
  either direction.
- `Offsets(starts)`: each note's start, one per note in the order of
  `hz` as given; the smallest 0, none negative, each less than the
  chord's length.

`Chord::natural_offsets` returns exactly the offsets `Natural` plays
for given notes, direction and seed, one per note in the order of `hz`:
a start for a caller's own `Offsets`.

Every note must start before the chord's length, under either spread. A
chord too short for its roll is
[`InvalidSpread`](errors.md#invalidspread) at the first note, in the
order of `hz`, that would start at or after it; leave room for the roll
in the chord's length.

### Accents

`Accent { index, boost_db }` brings one note out: `hz[index]` (its place
in `hz` as given), `boost_db` louder. Every note equal in pitch to it
gets the boost too. The boost is finite and at most 48 dB; below that
any finite value is allowed, a cut too, down to silencing the note (a
chord of that pitch alone is then silence).

The sound comes at note loudness, so a boost only shifts the balance: at
48 dB the other notes lie that far below the accented one, inaudible
beside it, and a larger value is a caller's mistake rather than a
balance. The bound also keeps the gain finite. An index the chord lacks
is [`AccentOutOfRange`](errors.md#accentoutofrange), a boost outside the
bound [`InvalidBoost`](errors.md#invalidboost).

The accent is gain alone; what a stronger or gentler pluck changes in
the timbre is the [emphasis](#emphasis)'s.

## Emphasis

`Note::emphasis` is how strongly a note is played, heard in its timbre
alone:

- **0**, the default: the sound as it is, to the bit, taken as
  mezzo-forte.
- **1**: the instrument's own fortissimo, the strongest it is played in
  ordinary music with the note still sounding as it should.
- **−1**: its own pianissimo.

So 1 is as far as each instrument goes, not an equal change on all of
them: a flute's low notes jump an octave when blown much harder, while a
piano's hammer goes from about 1 to 6 m/s. What lies past fortissimo, a
string rattling or a note cracking, is another sound and not a larger
value.

It never changes the level: a note still comes at note loudness, and a
caller that wants a stressed note louder too adds gain.

`Chord::emphasis` holds one value per note, in the order of `hz` as
given; empty, the default, is 0 for all. A note keeps its level against
the others, which is the [accent](#accents)'s to shift, and its start,
which is the [spread](#direction-and-spread)'s. The steps of a run take
none.

A value outside −1 to 1, NaN, or a chord's values not one per note are
[`InvalidEmphasis`](errors.md#invalidemphasis) on every instrument. A
valid one other than 0 is
[`Unsupported { .., Emphasis }`](errors.md#unsupported) where the
instrument has none, and **for now only the piano has it**
(`Instrument::supports(Capability::Emphasis)` tells):

- The piano, by how fast its hammer strikes: 1 m/s at −1, 3 m/s at 0,
  6 m/s at 1 ([piano](instruments/piano.md)). A judgement, not yet fitted.
  The planner can make up a piano's emphases from the notes
  ([expression](planner.md#expression)).
- To come, each fitted on its own ([roadmap](roadmap.md#later-versions)):
  the guitar, the harp, the flute, the clarinet and the voice.
- Never: the harpsichord and the organ, whose sound hardly depends on how
  hard a key is pressed; the plain tone, which has no player; and the
  claves and the metronome, whose hits have a
  [strength](instruments/claves.md) instead.
