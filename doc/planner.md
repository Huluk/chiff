# The planner

## How to use

A part is one performer's notes over time, the planner's input; a layer
is one distinct sound, rendered once and placed many times, its output.
Notes that sound alike share a layer: by default (`Variation::Same`),
or on an instrument without a seed, a part's repeated note is one layer,
placed twice.

A harp playing C4, D4 and C4 again, each 400 ms, from 0, 0.5 and 1 s:

1. `Session::new(48_000)` gives a session at 48 kHz, A4 at 440 Hz, in
   equal temperament.
2. `Part::new(Instrument::Harp(Harp::default()), Texture::Strums,
   events)`, the events three `Event::Note`s of
   `PartNote::new(Pitch::Key(60), start, length)` (62 for D4), is the
   part.
3. `session.plan(&part)` gives a `Plan` of two layers, C4 and D4, each
   to be rendered 580 ms long (27 840 samples), and three placements:
   layer 0 at sample 0, layer 1 at 24 000 and layer 0 again at 48 000,
   each 19 200 samples (400 ms) at gain 1, its last 1 920 (40 ms) faded
   out.
4. Each layer is named by `Layer::id`: render it once with
   `session.renderer().render_layer(layer)`, or take a kept render of
   that id.
5. Mix the placements by the formula of `Plan` into a buffer of
   `plan.samples()`, 67 200 samples (1.4 s): each adds its layer's
   samples from its `skip` on, `count` of them, times its gain, level
   and fade. Mix each part apart, then add the parts.

A flute playing D5, then C5 twice, each 500 ms, one after another from
0, 0.5 and 1 s, is `Texture::Line` of the same events on
`Instrument::Flute(Flute::default())`. The flute plays a line as its
runs: the first note with its own attack, the two that follow closely
tongued, quicker, each the start of a note alone, so the repeated C5 is
again one layer placed twice. Two layers: D5 of its own attack,
rendered 580 ms and 70 ms of the flute's breath after it, 31 200
samples; the start alone of C5, tongued at 0.45 of the flute's attack,
550 ms, 26 400 samples, its id ending in `-t3fdccccccccccccd-start-s0`.
Three placements, at samples 0, 24 000 and 48 000, each 24 000 samples
(500 ms) at gain 1, its last 2 400 (50 ms) faded out.

The rustdoc of `Session` holds both examples as code, run by
`cargo test`.

Level 2 of chiff, first stage: a `Session` plans a piece's `Part`s into
`Plan`s. A plan lists the level-1 sounds it needs (its layers) and
where each sounds (its placements); the caller renders or fetches the
layers by id and mixes the placements by one formula. Planning renders
nothing, and nothing in chiff renders or mixes a whole piece ahead.

## Sessions and tuning

A `Session` holds the sample rate (checked when it is made), A4 (440 Hz
by default; 220 to 880 Hz, which holds historical pitches, checked
when planned) and the tuning, a `Tuning::Table` of
a `TuningTable`; `Session::sample_rate`, `Session::a4_hz` and
`Session::current_tuning` read them. The tables:

- `TuningTable::equal()`: equal temperament;
- `TuningTable::twelve(offsets)`: twelve offsets in cents from equal
  temperament, C to B, the same in every octave;
- `TuningTable::scala(scl, kbm)`: a Scala scale and, if given, a
  keyboard map, as text. Without a map, degree 0 sounds on key 60; a
  scale of 12 notes is tuned so that key 69 is A4, any other so that
  key 60 is C4 in equal temperament from A4. With one, its reference key
  sounds at its own Hz whatever A4 is; its octave degree 0 means the
  scale's size; mapping entries it leaves out are unmapped.

`Session::plan_all` plans the parts of one piece together, on one time
axis from 0, one plan per part; `Session::plan` plans one part alone.
A key's Hz is found inside planning only, the same in every part;
`Pitch::Exact` is a key and cents off equal temperament, never
retuned.

## Parts and textures

A `Part` is one performer's events (`PartNote`s and `PartChord`s,
times in µs, in any order) on one instrument, in one texture. This
version plans three:

- `Texture::Alone`: one note or chord on its own (no event: silence).
  A chord sounds as level 1 plays it on the harp and the guitar, and as
  notes struck together (or at the offsets of `Spread::Offsets`, each
  held to the chord's end) elsewhere, an accent's boost on every note
  of the accented pitch.
- `Texture::Strums`: chords as strokes, on the harp and the guitar; a
  note is a stroke of one string.
- `Texture::Line`: notes one after another, in the order they start,
  on the plain tone, the piano, the harp, the harpsichord, the guitar,
  the flute and the clarinet (see the rules below). A chord, or a note
  starting before the one before it ends, is an `InvalidEvent` there.

A note's `join` is `Join::Auto` (its instrument's own attack, or in a
line on the flute and the clarinet the attack their runs choose); on the
flute and the clarinet `Join::Onset` starts it with that onset, a
tongued one as level 1's `Onset::Tongued`, its attack fraction in
its layer's id. `Join::Slur` is `Unsupported` in every texture for now
(a line slurs where `Join::Auto` chooses to), as is any join but
`Auto` on other instruments.

A part is checked in a fixed order: the session; whether the instrument
plays the texture (`Unsupported`, before the events, which mean nothing
without it); each event in its order in `events`; then the part as a
whole (the flute's vibrato, the part's gain).

`Texture::Harmony` is `Unsupported` on every instrument for now, as is
any part on the claves or the metronome, and on the organ or the voice:
their notes depend on their length from the start, so a layer rendered
longer is not the shorter note.
`Part::time_scale`, `Part::sections` and the events' weights are kept
for those textures and do not change a plan yet.

## Layers and ids

A layer is a level-1 note or chord at note loudness. Its `LayerId`
holds what its samples depend on, its length aside: the id's format
(`k1`), the instrument and its options (the guitar's strings and
attack, the flute's kind and the bits of its vibrato), the model's
`revision`, the sample rate, the kind of sound, the bits of each Hz, a
chord's accent, direction and spread, and the seed where the model uses
one (not on the plain tone or the harp), and a note's tongued onset
(none at an attack fraction of 1, which sounds as `Onset::Natural`)
and, for the start alone of a tongued note in a line, `start`.
Fields are apart by `-`, which none holds: two ids never print
alike. `LayerId::as_str` gives the id in ASCII letters, digits, `-`
and `_`; a chord's id grows with its notes and may be longer than the
255 bytes many file systems take for a file's name, so a caller naming
files by ids shortens long ones (by a hash, say). A plan lists each id
once, in the order of its first use.

A layer is rendered as long as its plan's longest use of it needs:
that note's held length (up to where `Part::fade_out_at` cuts it) and
a coda of 80 ms (the plain tone's 20 ms), at least the fade-out at the
end of every render (80 ms; the plain tone's 20 ms, the clarinet's
60 ms), and at least 580 ms but on the plain tone and the clarinet,
which are rendered for their own length (a clarinet note of its own
attack in a line as its runs render it: 1.5 s, a longer one in whole
seconds); at most 20 s. Its placements
cut each note where it ends and fade it there, so the coda is not
heard.

A layer is never longer than level 1's longest note, 20 s. A note held
into the coda before it (held over 19.92 s; the plain tone, whose coda
is 20 ms, over 19.98 s) sounds to the layer's end instead, up to its
coda longer than held, faded by the layer's own fade-out alone, not by
the release; a note held over 20 s is `InvalidLength` at its event.

`Layer::keep` marks the layers worth keeping: notes of the piano, the
harpsichord and the flute.

### Longer renders of an id

A layer rendered longer is bit-equal to a shorter one of the same id
up to the shorter one's coda, so a caller may serve a shorter layer
from a longer render it keeps, and choose the length it keeps. This
holds, as measured at 44.1 and 48 kHz from 65 Hz to 2 kHz against
renders of 1.6, 3, 5 and 20 s, and in steps of 1 ms from 450 to 800 ms
at 24, 44.1, 48 and 96 kHz from 27.5 to 880 Hz against 3 and 8 s:

| Instrument | Holds for renders from |
|---|---|
| Flute | every length within its range |
| Piano, guitar (steel and nylon, notes and chords), harpsichord | 480 ms (one nylon chord at 41 Hz: 538 ms) |
| Harp (notes, chords, strokes) | 580 ms |
| Plain tone | never: differences up to −41 dBFS at 0.5 s, −48 dBFS at 1.5 s, −67 dBFS at 2 s, −150 dBFS at 5 s, against 20 s |
| Clarinet | never: differences up to −8 dBFS at 200 ms, −15 dBFS at 0.5 s, −37 dBFS at 1 s, −43 dBFS at 1.6 s, −54 dBFS at 5 s, against 20 s |

Below those lengths a render's level is measured over the loudest 400 ms
it has, so a shorter render comes out louder: a 300 ms strum by 0.27 dB,
a 300 ms piano note by 0.13 dB, up to −17 dBFS in difference at 100 ms.
So the planner renders every layer for at least 580 ms, the harp's
length: from there the guarantee holds on every instrument but the
plain tone and the clarinet, whose levels are measured over their
whole render; they are rendered for their own length. Below its range
(under 65 Hz) the flute's renders differ at every length measured (up
to −29 dBFS at 800 ms).
`renders_of_an_id_agree_up_to_the_shorter_coda` checks 580 ms of each
instrument (the flute also tongued) against 1.6 s, at 82.4 and 110 Hz
at 48 kHz and 440 Hz at 44.1 kHz, not the whole table.

## Placements and the mix

A `Placement` places one layer once: from the plan's sample `at`, read
from `skip`, `count` samples at most, at `gain` (event, part and rules
in one, linear), at `level` gliding by `glides`, its last `fade_out`
samples faded by a raised cosine. The part's `PartFade` fades its sum.
The formula is in the rustdoc of `Plan`.

Placements are in the order they are mixed, by `at`, events with equal
starts in their order in the part. `Plan::placements_in(range)` gives
those that may sound in a stretch, from the first that ends after its
start to the last that starts before its end: mixed alone, they give
the stretch bit for bit as the whole does.

The rules of this version:

- A note or chord alone fades out over the last 80 ms of its length on
  the piano, the harp, the harpsichord and the guitar, else the last
  50 ms (Tontreffer's `legatoRelease`, `sequenceRelease`).
- A stroke fades out over its last 40 ms, right into the next stroke.
- A chord of no pitches is checked as level 1 checks a chord (offsets
  on it are an `InvalidSpread`) and is silence: no layer, no
  placement.
- Strokes that overlap add.
- A line on the flute and the clarinet follows the rules of their runs
  (level 1's `Run`), the same code: a gap between notes is a rest;
  `Join::Auto` slurs a note of another pitch that starts where the one
  before ends, either shorter than 120 ms, and tongues the others, with
  the attack their length and a gap under 250 ms choose. A pitch has a
  layer for each attack it speaks with: its own attack, or the start
  alone of a quicker one (550 ms), which, where the note sounds into
  their crossfade, goes on as the layer of its own attack: two
  placements crossfading by glides over 50 ms from 500 ms. A slurred
  note is read from a rising zero crossing within a period of its entry
  (`Skip::RisingFrom`), rising in by a glide while the note before fades
  out; one that goes on is read from its entry itself (`Skip::At`), its
  start and the layer of its own attack from the same sample, so that
  they crossfade in phase. A note fades out over 50 ms where it ends.
- A line on the other instruments (Tontreffer's `SequenceRequest`):
  each note is held to its end, on the piano, the harp, the harpsichord
  and the guitar 60 ms into the next note (`legatoOverlap`) and through
  a rest up to the next note; right before a repeat of its pitch it
  stops 50 ms early, a quarter of its length where that is at most
  100 ms; through a rest up to a repeat, 50 ms before it, whatever its
  length; faded out by its release. A note that so sounds no sample
  has no placement.
- `Part::fade_out_at`: the part fades out linearly over 2 s and ends
  there; sounds after it are dropped, those over it cut, their layers
  rendered only as long as they then sound (a 5 s plain tone faded out
  from 0: 2.02 s).
- Gains: the event's and the part's, in dB, at most 48 dB; the
  accent's boost on struck chords.
- `Variation::Same` gives every sound the part's seed;
  `Variation::PerSound` a seed from the part's seed, the sound's start
  and its pitches (SplitMix64), so a note inserted elsewhere changes no
  other. The plain tone and the harp ignore the seed:
  their sounds alike stay one layer.

### Fixtures for mixers

`crates/chiff/fixtures/mix.txt` holds placements, layers and the
samples the formula gives, for any caller's mixer to be checked
against: `case` (name, length, the part's fade), `layer` (f32 bits),
`place` (layer, at, skip as a sample or `rising:from:within`, count,
fade-out, gain and level as f64 bits, glides as `at:over:to-bits`),
`span` (from, to and the samples). Tontreffer's `NotesMixer` wrote
them; chiff's reference mixer (tests only) matches them whole and by
stretches.

`crates/chiff/fixtures/planner.txt` holds Tontreffer's guitar strums,
notes and chords, the Hz and gains of their layers and their mix:
chiff's plans of the same events, mixed by the formula, match the strums
whole and the notes and chords up to their release fade.

A line on the flute or the clarinet mixed by the formula is level 1's
`Run` of the same notes, bit for bit, but:

- in the 50 ms where a tongued note crossfades into the layer of its
  own attack: the run adds the two before rounding to f32, the formula
  one after the other, at most one f32 ulp apart;
- on the flute, where a note of its own attack sounds to within 80 ms
  of the length the run renders it for (1.6 s, a longer one in whole
  seconds), and below 65 Hz: the planner renders the flute for a note's
  length (see "Longer renders of an id");
- where a slurred note goes on: the run reads it from a zero crossing,
  the plan from its entry, up to a period earlier.

The run holds a loud mix to its peak limit, the plan leaves that to the
caller.

Known limits of this version:

- `Join::Slur` stays `Unsupported` in a line (the owner's decision); a
  line slurs where `Join::Auto` chooses to.
- Notes of a line that overlap or start together are an
  `InvalidEvent`: chords and voices are `Texture::Harmony`'s.
- A line ignores the events' weights until accents by weight come.
- `Part::time_scale` does not scale a line's slur limit (120 ms) or
  phrase gap (250 ms).
- Whether a tongued note's start goes on is decided for its pitch,
  attack and seed together, by the longest of their notes, as the runs
  do; a note of them that ends before the crossfade has no placement of
  the layer of its own attack.
- The 19.92 s cap is tested on what a note reads from its layer, not on
  how long it is held: a slurred flute note held about 19.9 s may be
  capped, and so skip its slur's fade-out.

Later steps: `Texture::Harmony`; the C interface's plans; accents by
weight; level 1's `Run` rendered through a plan and the formula, a step
of its own, as it changes runs (by an ulp in their crossfades) against
their parity with Tontreffer.

Known deviations from the app, kept:

- The app's cut fades one sample later than the formula, so the two
  differ in the release fade only.
- The app's `LayersMixer` rounds each layer times its gain to f32
  before adding it; the formula rounds each sum only: 1 ulp apart
  (−138.5 dBFS) on a piano chord with help.
- The app renders the plain tone and the clarinet for 1.5 s whatever
  a note's length; the planner renders them for their length, so their
  notes differ from the app's throughout. The table above shows how
  much against 20 s renders, a stand-in for the app's 1.5 s ones: the
  clarinet up to −8 dBFS at 200 ms, the plain tone up to −41 dBFS at
  0.5 s.
