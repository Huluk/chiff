# The planner

## How to use

A track is one performer's notes over time. The planner turns it into the
sounds to render and where each one sounds, which
[the timeline](timeline.md) then does.

A harp playing C4, D4 and C4 again, each 400 ms, from 0, 0.5 and 1 s:

1. `Session::new(48_000)` gives a session at 48 kHz, A4 at 440 Hz, in
   equal temperament.
2. `Track::new(Instrument::Harp(Harp::default()), Style::Strums,
   events)`, the events three `Event::Note`s of
   `TrackNote::new(Pitch::Key(60), start, length)` (62 for D4), is the
   track.
3. `Part::track(&session, &track)` plans it, and [the
   timeline](timeline.md) renders and mixes it.

Inside, a plan lists the level-1 sounds the track needs, its *clips*, each
rendered once and placed many times, and where each one sounds, its
*placements*. This one has four clips, C4 and D4 held and the release of
each, and six placements, a held note and its release for each of the three.
Callers do not see either; [clips](#clips-and-ids) and
[placements](#placements-and-the-mix) are described here for the rules they
follow and for work on chiff itself.

## Sessions and tuning

A `Session` holds the sample rate (checked when it is made), A4 (440 Hz
by default; 220 to 880 Hz, which holds historical pitches, checked
when planned) and the tuning, a `Tuning::Table` of
a `TuningTable`; `Session::sample_rate` and `Session::a4_hz` read
the first two. The tables:

- `TuningTable::equal()`: equal temperament;
- `TuningTable::twelve(offsets)`: twelve offsets in cents from equal
  temperament, C to B, the same in every octave;
- `TuningTable::scala(scl, kbm)`: a Scala scale and, if given, a
  keyboard map, as text. Without a map, degree 0 sounds on key 60; a
  scale of 12 notes is tuned so that key 69 is A4, any other so that
  key 60 is C4 in equal temperament from A4. With one, its reference key
  sounds at its own Hz whatever A4 is; its octave degree 0 means the
  scale's size; mapping entries it leaves out are unmapped.

Give one session to every track of a piece. A key's Hz is found inside
planning only, the same in every track; `Pitch::Exact` is a key and cents
off equal temperament, whatever the tuning.

## Tracks and styles

A `Track` is one performer's events (`TrackNote`s, `TrackChord`s and
`TrackHit`s, times in µs, in any order) on one instrument, in one style.
This version plans five:

- `Style::Single`: one note or chord on its own (no event: silence).
  A note alone on the flute or the clarinet is planned as a melody of
  that note, so under `Join::Auto` it starts as a phrase does: tongued
  where it is short against the instrument's attack
  ([tonguing](articulation.md#tonguing-under-auto)), or a tap of 150 ms
  would end before the flute has spoken. `Join::Onset(Onset::Natural)`
  keeps the instrument's own attack.
  A chord sounds as level 1 plays it where the instrument has chords (the
  harp, the guitar, the piano, the harpsichord, the organ): one clip, as
  loud as one note. On the plain tone, the flute and the clarinet it is
  notes struck together (or at the offsets of `Spread::Offsets`, each
  held to the chord's end), each as loud as alone, so the chord is louder
  the more notes it has; an accent's boost is on every note of the
  accented pitch.
- `Style::Strums`: chords as strokes, on the harp and the guitar; a
  note is a stroke of one string.
- `Style::Hits`: hits of the claves and the metronome (`TrackHit`), plain
  or accented, each a clip of its own strength, sounding whole over the
  next; only the track's fade-out cuts one short. A hit in any other
  style, and a note or a chord in this one, is an `InvalidEvent`. Hits
  sound at hit loudness ([loudness](concepts.md#loudness)), the track's
  gain sets them against the notes.
- `Style::Melody`: notes one after another, in the order they start,
  on the plain tone, the piano, the harp, the harpsichord, the guitar,
  the flute, the clarinet, the organ and the voice (see the rules below).
  A chord, or a note starting before the one before it ends, is an
  `InvalidEvent` there.
- `Style::Harmony`: a part of a song as written, chords, voices and two
  hands (`TrackNote::hand`) together, led by the highest line, a given
  line or nothing, or every note as loud as alone (`Lead`), on the plain
  tone, the piano, the harp, the harpsichord, the guitar, the flute, the
  clarinet and the organ (see the rules below). Notes may overlap and start together; a chord event
  is its notes one by one, each with its own seed; an accent, a falling
  direction or explicit offsets on it are `Unsupported`
  (`Capability::Harmony`).

A note's `join` is `Join::Auto` (its instrument's own attack, or in a
melody on the flute and the clarinet the attack their runs choose); on the
flute and the clarinet `Join::Onset` starts it with that onset, a
tongued one as level 1's `Onset::Tongued`, its attack fraction in
its clip's id. `Join::Slur` is `Unsupported` in every style for now
(a melody slurs where `Join::Auto` chooses to), as is any join but
`Auto` on other instruments but the organ, which plays
`Join::Onset(Onset::Natural)` as `Auto`, as its runs do.

A track on the voice is one singer, who sings `Style::Single` and
`Style::Melody`; `Style::Harmony` and chords are `Unsupported`. A choir
is a track for each singer, with a persona and a seed of its own
([blend](instruments/voice.md#blend)); who sings which note is the
caller's, with [`VoiceType::range`](instruments/voice.md#voice-types) as a
guide. `TrackNote::phone` is what is sung on a note, else the voice's
own phone. In a melody a hum by a voice that sings a vowel, or the other
way round, is `Unsupported` (`Capability::Phone`), as is any phone on
another instrument. `Join::Onset(Onset::Natural)` starts a new line.

A `TrackNote::emphasis`, and a `TrackChord::emphasis` of one value per
note, is how strongly a note is played, heard in its timbre alone
([emphasis](articulation.md#emphasis)): level 1's, carried in every style
but `Style::Hits`, in a harmony with each note of a chord. It changes
neither gain nor timing, and is apart from the weight. Notes of other
emphases are other clips. The piano and the guitar have an emphasis; every
other instrument refuses any but 0.

On the organ, each note is played on its written key (`Note::key`):
`Pitch::Key(k)` on k, `Pitch::Exact` on its key whatever its cents.
The key decides the compass's edges, the ranks' break-back and the
reeds' levels; the Hz, the session's, everything else
([organ](instruments/organ.md#keys)). A note is refused only where
every drawn rank would be silent at the rate: `InvalidPitch` at its
event, as level 1 refuses it, not for a key outside F1 to C7.

A track is checked in a fixed order: the session; whether the instrument
plays the style (`Unsupported`, before the events, which mean nothing
without it); a voice's options (its vibrato, singer, phone and
approach); a harmony's tempo factor; each event in its order in `events`;
then the track as a whole (the flute's vibrato, the track's gain).

Any track on the claves or the metronome but one of `Style::Hits` is
`Unsupported`, as is one of hits on any other instrument and
`Style::Strums` on every instrument but the harp and the guitar. On an
organ of `OrganTouch::Articulated` a level-1 `Sound::Run` is
`Unsupported`, a melody and a harmony are not; `Style::Single` plans such
an organ's note as a plain note. `Track::sections` change a harmony and
a melody on the organ; the weights of chords a harmony alone; a note's
weight accents it in a melody and a harmony. `Track::tempo_factor`
is Tontreffer's `tempoFactor`: a harmony's chord window and gaps, in written
time, are divided by it and rounded to the µs as the app does
(`InvalidTempoFactor` where it is not finite and above 0); other styles
ignore it, as they do `TrackNote::hand`.

## Clips and ids

A clip is a level-1 note, chord or hit, or a voice's legato line, at its
level-1 loudness. Its `ClipId`
holds what its samples depend on, its length aside: the id's format
(`k1`), the instrument and its options (the guitar's kind and
attack, `piano_pedal` for the piano with its pedal down (`piano_upright` and
`piano_upright_pedal` for the upright), `harp_folk` for the folk harp, the
flute's kind
and the bits of its vibrato), the model's
`revision`, the sample rate, the kind of sound, the bits of each Hz, a
chord's accent, direction and spread, the bits of an emphasis other than
0 (`-e`, of a chord's notes apart by `_`), a hit's strength (`hit`,
`hit-acc`), and the seed where the model uses one (not on the plain tone
or the metronome), and a note's tongued onset
(none at an attack fraction of 1, which sounds as `Onset::Natural`)
and, for the start alone of a tongued note in a melody, `start`. On the
organ the id also holds the registration (its stops as bits), the note's key
(clamped to F1 to C7, as the organ reads it) or those of a chord
(`organ_06`, `-k73`, `-k60_67`), so that two clips of one id are
the same length; `touch` changes no note and is not in it. A
harpsichord's holds its stops as bits too where they are not the default
(`harpsichord_01`). So does a
voice's: its base, what its singer and its options change of the
defaults, its phone, and the length of its note, or of each note of its
line with the note's Hz and phone.
Fields are apart by `-`, which none holds: two ids never print
alike. An id is of ASCII letters, digits, `-` and `_`. A plan lists each
once, in the order of its first use.

A clip is rendered as long as its plan's longest use of it needs:
how long that note is held (up to where `Track::fade_out_at` cuts it),
the [release](#note-ends) its placement fades out over, and
a coda of 80 ms (the plain tone's 20 ms, the piano's and the guitar's
200 ms), at least the fade-out at the
end of every render (80 ms; the plain tone's 20 ms, the clarinet's and
the organ's 60 ms), and at least 580 ms but on the plain tone, the
clarinet and the organ, which are rendered for their own length; at
most 60 s. Its placements
cut each note where it ends and fade it there, so the coda is not
heard. The voice is rendered for the length of its note or
line and its release, and fades itself out; where the track's fade-out ends within one, it
is still rendered whole and cut there.

A clip is never longer than level 1's longest note, 60 s. A note held
into the coda and the release before it (held to within 0.2 s of 60 s) sounds to the
clip's end instead, faded by the clip's own fade-out alone, not by
the release; a note held over 60 s is `InvalidLength` at its event.

### Longer renders of an id

A clip rendered longer is bit-equal to a shorter one of the same id
up to the shorter one's coda, so a timeline renders two clips of one id
once, at the longer's length. This holds, as measured at 44.1 and 48 kHz from 65 Hz to 2 kHz against
renders of 1.6, 3, 5 and 20 s, and in steps of 1 ms from 450 to 800 ms
at 24, 44.1, 48 and 96 kHz from 27.5 to 880 Hz against 3 and 8 s:

| Instrument | Holds for renders from |
|---|---|
| Flute | every length within its range |
| Harpsichord, notes and chords | 480 ms |
| Guitar, notes and chords | 580 ms (its coda 200 ms), as checked at 82.4 to 440 Hz against 1.6 s |
| Piano, notes and chords | 580 ms (its coda 200 ms), as checked at 27.5 Hz to 2.6 kHz against 3 s |
| Harp (notes, chords, strokes) | 580 ms |
| Plain tone, clarinet | every length, as checked from 30 ms at 110 Hz to 1 kHz against 20 s |
| Organ, notes and chords | every length, as checked from 20 ms at 65 Hz to 1 kHz against 4 s |
| Voice | not applicable: the id holds the length |

The plain tone, the clarinet and the organ take their level from 1.5 s of the note
however long the render, so they are rendered for their own length. The
planner renders every other clip for at least 580 ms, the harp's length:
from there the guarantee holds on every instrument. Below its range
(under 65 Hz) the flute's renders differ at every length measured (up
to −29 dBFS at 800 ms).
A chord with offsets of its own whose last note starts late (measured
with 150 ms between notes) can differ too, up to −18 dBFS, as its loudest
400 ms may end past the shorter render.
`renders_of_an_id_agree_up_to_the_shorter_coda` checks 580 ms of each
instrument (the flute also tongued, and a chord where it has them)
against 1.6 s, at 82.4 and 110 Hz
at 48 kHz and 440 Hz at 44.1 kHz, not the whole table.

## Placements and the mix

A `Placement` places one clip once: from the plan's sample `at`, read
from `skip`, `count` samples at most, at `gain` (event, track and rules
in one, linear), at `level` gliding by `glides`, its last `fade_out`
samples faded by a raised cosine. Where it has `goes_on`, it reads its
clip going on as another: the two crossfade by raised cosines over
`over` samples from `from`, summed before rounding to f32. The track's
`TrackFade` fades its sum.
The formula is in the docs of `Plan` (`crates/chiff/src/plan/mod.rs`).
`release` says that it is the release of a note let go, not a note
([below](#note-ends)): the formula does not read it.

Placements are in the order they are mixed, by `at`, events with equal
starts in their order in the track. `placements_in(range)` gives
those that may sound in a stretch, from the first that ends after its
start to the last that starts before its end: mixed alone, they give
the stretch bit for bit as the whole does.

The rules of this version:

- How a note ends that no other follows on is said under
  [note ends](#note-ends), for every style: the rules here say when it is
  let go, how it joins the next, and how it fades with `NoteEnd::Fade`.
- A note or chord alone is let go at the end of its length; with
  `NoteEnd::Fade` it fades out over the last 80 ms of it on
  the piano, the harp, the harpsichord, the guitar and the organ, else
  the last 50 ms (Tontreffer's `legatoRelease`, `sequenceRelease`).
- A stroke is let go at the end of its length or by the next stroke; with
  `NoteEnd::Fade` it fades out over its last 40 ms, right into the next.
- A chord of no pitches is checked as level 1 checks a chord (offsets
  on it are an `InvalidSpread`) and is silence: no clip, no
  placement.
- Strokes that overlap add.
- A melody on the flute and the clarinet follows the rules of their runs
  (level 1's `Run`), the same code: a gap between notes is a rest;
  `Join::Auto` slurs a note of another pitch that starts where the one
  before ends, either shorter than 120 ms, and tongues the others, with
  the attack their length and a rest before them choose. A pitch has a
  clip for each attack it speaks with: its own attack, or the start
  alone of a quicker one (550 ms), which, where the note sounds into
  their crossfade, goes on as the clip of its own attack (`goes_on`)
  over 50 ms from 500 ms. A slurred note is read from a rising zero
  crossing within a period of its entry (`Skip::RisingFrom`), rising in
  by a glide while the note before fades out, also one that goes on:
  the crossing is found in its start going on as the clip of its own
  attack. A note fades out over 50 ms up to where the next begins.
- A melody on the organ follows the rules of its runs, the same code
  (`organ::run::plan`): a gap between notes is a rest; with
  `OrganTouch::Legato` a note is held 80 ms into the next of another
  pitch, as a pipe speaks on, and to its end before a rest and as the
  last; with `OrganTouch::Detached` for 0.8 of its length, at most as
  long as legato; with `OrganTouch::Articulated` a note of a weight
  below 0.5 as the harpsichord holds it (see accents below), at most as
  long as legato, the others, those without a weight too, legato; before
  a repeat of its pitch and key (right after it) it stops by half its
  length, at most the unit of value of its section and 1 s, sounding at
  least 50 ms (Dupré). A note's section is given by how many of
  `Track::sections` are at or before its start; without any, the whole
  melody is one. In every touch a note of weight 1 starts late (see
  accents below): its end is still counted from its written start, but
  the note before it, of another pitch, sounds on to 80 ms past the late
  start, and its own 50 ms before a repeat count from there. Each pitch,
  key and seed is one clip, rendered as long as its longest note sounds,
  as the runs render it; each note held into the next is cut there and
  faded out over its last 80 ms.
- A melody on the voice is sung as its runs are, the same code
  ([runs](instruments/voice.md#runs)): each legato line, up to a rest, a
  repeat of the pitch or a note started anew, is one clip, placed whole,
  sung from its first note's seed; a line sung again is the same clip. A
  note of another gain than the one before is reached in the same 80 ms as
  its pitch. Weights are not read, as in the app, whose sung melodies have
  no accents. A line over 60 s, the longest run, is an `InvalidLength` at
  its first note. A voice's note alone is level 1's note. Among others the
  room of a note or a line rings 50 ms past its release. A line that sounds no
  sample has no placement.
- A harmony is Tontreffer's `TrackRequest`, rule for rule, its times
  of written time (the 30 ms chord spread, the 150 ms chord span, the
  15 ms touching gap, the 250 ms phrase gap) divided by
  `Track::tempo_factor` and rounded to the µs, as the app does, to the
  bit. Each hand's notes, in order of start, make
  chords of the notes starting within 30 ms of the one before, at most
  150 ms after the first; a pitch twice in a chord sounds once, from
  its first start to its last end, at its strongest weight. A chord's
  lead is its highest note of the given line (a note of its key there
  starting within the spread), else its highest; with a lead, a chord's
  lead sounds as a note alone and every other note at 0.355 / √(k − 1)
  of it, at least 0.178 (k pitches in the chord); without a lead every
  note so, a note alone at 0.355, block chords on the piano and the
  organ twice that. With `Lead::Equal` every note sounds as a note alone, at
  its own gain, and on the organ none is held through a note of its pitch in
  the next chord: for notes that bring their balance with them, as those of
  [a MIDI file](../crates/chiff-midi/README.md) recorded from a player; the
  expression and the rubato take its highest notes for the melody. A chord
  is accented by its strongest weight, as a
  melody's note. Each note sounds to its end plus the release (its
  [own](#note-ends); with `NoteEnd::Fade` 80 ms on
  the piano, the harp, the harpsichord, the guitar and the organ, 50 ms
  on the others), on the flute, the clarinet and the plain tone up to
  the next start, and fades out over the release. A repeat of its pitch
  and key cuts a note still sounding: in a track with a lead every
  note, without one on the guitar, the flute, the clarinet, the plain
  tone and the organ; only a track without a lead on the piano, the
  harp and the harpsichord sounds on under a repeat. With `NoteEnd::Fade`
  the harp's is cut 80 ms after the repeat starts, so that the string is
  not silenced for its next pluck. Any other note stops
  before the repeat (on the flute and the clarinet where it starts,
  else 50 ms before it where the repeat is over 100 ms after the
  note's start, else a quarter of the time to it earlier; on the
  organ, where the repeat starts no more than the spread after the
  note's end (a repeat starting long before it counts too), as an
  organ melody's note stops (Dupré), by the unit of value of its
  section,
  `Track::sections`), but never before the middle between the start of
  the last chord it was held into and the repeat. On the organ, legato,
  a note is held into the next chord starting within the spread of its
  end, to that start (or its end, the later) plus the release, else to
  its end; detached, it sounds 0.8 of its length; articulated, a note
  of a weight below 0.5 is held as the harpsichord holds it (see
  accents below), the others legato. Legato and articulated, a note is
  held through a note of its pitch and key starting no more than the
  spread after where it stops (earlier counts too), where that note is
  a chord tone (of a chord of two or more, in both hands; not the
  chord's lead, in the lower hand not of the given line), gliding to
  its new level over the release, for up to 60 s from
  its start to that note's end. The upper hand on the flute and the
  clarinet is a line, phrased as in a melody but as written: a note up
  to 15 ms after the end of the one before is slurred to it (taking
  over by a glide in over the 10 ms crossfade and read from a rising
  zero crossing), one under 250 ms after it tongued closely. Each pitch,
  seed and attack is one clip, rendered as long as its longest note
  sounds; a note's level is the placement's `level`, its gain and the
  track's its `gain`.
- A melody on the other instruments (Tontreffer's `SequenceRequest`):
  each note is held to its end, with `NoteEnd::Fade` on the piano, the
  harp, the harpsichord
  and the guitar 60 ms into the next note (`legatoOverlap`) and through
  a rest up to the next note; before a repeat of its pitch, right after
  it or after a rest, it stops 50 ms early, or a quarter of the time
  between the two starts where that is at most 100 ms, but on the harp,
  whose string sounds on into its next pluck as into any other note, never
  silenced for it; faded out by its release. A note that so sounds no sample
  has no placement.
- `Track::fade_out_at`: the track fades out linearly over 2 s and ends
  there; sounds after it are dropped, those over it cut, their clips
  rendered only as long as they then sound (a 5 s plain tone faded out
  from 0: 2.02 s).
- Gains: the event's and the track's, in dB, at most 48 dB; the
  accent's boost on struck chords.
- Accents by weight, in a melody and a harmony (Tontreffer's
  `accentGain`): a note's gain times +2 dB at weight 1 (a downbeat),
  +0.85 dB at 0.5, 0 dB at 0.3 (a beat), −1.5 dB at 0.15, down to −2 dB,
  by the log of the weight between; on the plain tone, the piano, the
  harp, the guitar, the flute and the clarinet. The harpsichord and the
  organ accent by time instead (Tontreffer's agogic accents): in a
  melody of more than one note, or of one starting after 0 (a rest
  before it), a note of weight 1 starts a sixth of its length late, at
  most 30 ms. On the harpsichord a note from 0.5 to below 1 stops at its
  end at the latest (no ring into the next; the organ's rings on); below
  0.5, on the organ only where articulated, it is held 82 % of its
  length (from 0.3), 65 % (from 0.15) or 58 %, at least 50 ms, never
  longer than it would be. A melody can hold no rest after its last
  note: one note alone at 0 starts on time, where the app delays it
  before a rest. A note without a weight is not accented, as the app's
  melodies without weights: at its gain, and on the harpsichord and the
  organ on time and held as written. Weight 0 is −2 dB, and held 58 % on
  the harpsichord and the articulated organ, as in the app. Neither is
  ever accented by loudness, and in a harmony neither starts a downbeat
  late.
- `Variation::Same` gives every sound the track's seed;
  `Variation::PerSound` a seed from the track's seed, the sound's start
  and its pitches (SplitMix64), so a note inserted elsewhere changes no
  other. The plain tone ignores the seed: its sounds alike stay one clip.

### Note ends

A written length is how long a note is held, as in all of chiff
([a note's length](concepts.md#a-notes-length)): its release comes after
it. So a track sounds on past the end of its last note: `Part::held` is
where that is let go, `Part::samples` where the last sound is over. What
comes next, a repeat of the piece, say, starts at `held`.

`Track::note_end` chooses:

- `NoteEnd::Release` (the default): each note is let go at its end and its
  release follows.
- `NoteEnd::Fade`: each note ends within its length, in the plain fades of
  the rules above, as in Tontreffer.

How a release sounds is the instrument's:

| Instrument | After the end |
|---|---|
| [Piano](instruments/piano.md#release), [harp](instruments/harp.md#release), [harpsichord](instruments/harpsichord.md#release), [guitar](instruments/guitar.md#note-ends) | a release of its own, a second placement |
| Organ, flute | the note's placement goes on, fading out over 80 ms (the flute's breath with its tone) |
| Clarinet | likewise, over 60 ms |
| Plain tone | likewise, over 20 ms |
| Voice | in its clip, over 100 ms for a note alone, 80 ms for a line |

Where the next note of a line follows on, nothing changes with
`NoteEnd::Release` on the instruments whose placement goes on: a note
slurred, tongued or held into the next joins it as the rules above say.
Only a note before a rest, or the last, sounds on, and it is over where the
next starts at the latest.

On the piano, the harp, the harpsichord and the guitar each note has two
placements: the held note, its
`fade_out` 0, and from the next sample on its release, `release` true, at
the same gain and level. The release's clip (`Sound::Release`) starts at
the sample the held clip would have gone on with, so there is no
crossfade and the mix formula stays as it is. For them:

- A note is let go at its written end, or earlier where the player lets go
  earlier: before a repeat of its pitch, and where its weight holds it short.
  It never sounds in full past that point: a melody's 60 ms into the next note
  and its ringing on through a rest are left out, as the release takes their
  place. Only a harp's strings are let go 17 ms after it, as the next speak: a
  string is touched and pulled for that long before it sounds.
- A new stroke on a key always ends the sound of that key before it. A repeat
  of a pitch cuts the note before it by the rules above, also in a harmony
  without a lead, where with `NoteEnd::Fade` it sounds on. The release fades
  out over 10 ms to where the stroke starts. A note let go less than 10 ms
  before that stroke keeps its plain fade, without a release, ending where the
  stroke starts at the latest. A string of the harp is not cut: let go at most
  50 ms before it is plucked again it rings on to there, where the finger
  stops it, and what is left of its swing sounds on under the new pluck. That
  is by ear: in the recordings of HARPSET a string repeated after 0.3 to 0.4 s
  is mostly stopped some 0.1 s before, and the sound falls by about 20 dB,
  though never to silence. A strum (`Style::Strums`) on the guitar stops all
  strings of the one before.
- Two more keep it: a note held over 59.92 s (59.8 s on the piano and the
  guitar), and one sounding to the end of the track's fade-out. A release that
  would sound past that end is cut there.
- A release rings for at most `MAX_RELEASE`, 2 s, so a track ends at most
  2 s after its last note is let go. Only the piano's keys above D♯6,
  which have no damper, ring that long; its others 300 ms, in the bass up
  to 406 ms, the harp's 300 ms, the harpsichord's 400 ms, in the bass up to 812 ms.
- Held clips keep their ids and are shared as before, also with a track
  of `NoteEnd::Fade`. A release's clip has an id of its own, with `rel`
  for its kind and the time held (`-l400000`): notes of one pitch and
  seed held for as many samples share it.
- A chord alone is let go as a whole: one held clip and one release, all
  its notes' releases at the chord's level, with `crel` and the samples
  held (`-crel24000`) for its kind.
- The placements are in the order they are mixed, by `at`: a release
  comes after the notes that start before it.

### Hands

`split_hands(track)` guesses which hand of a pianist plays each note of a
harmony, for a track that does not say: it takes the track and returns it
with `TrackNote::hand` set. It comes first, as the expression and the
planner level each hand apart:

```rust
let track = improvise::expression(split_hands(track), 0.5);
let part = Part::track(&session, &track)?;
```

It searches the most comfortable way to play the notes. Chord by chord (notes
within 30 ms) the lowest go to the lower hand and the others to the upper; a
hand pays for each jump, less the longer it had for it, for stretching over
about an octave, notes it still holds included, for notes on the other side
of B3, for playing while it holds a note, and for idling. The amounts are
fitted to piano parts of the OpenScore Lieder Corpus (CC0; see
[credits](../CREDITS.md)), taking the staff a note is written on for its
hand. In 495 songs by 42 composers it was not fitted to, 91 % of the notes
go to their staff, against 84 % for a split at middle C. It errs most where
the hands share a register, as with broken chords above middle C close under
the melody.

A chord event with notes for the lower hand becomes its notes, as a chord
event is all of the upper hand; a note's place in the events, which errors
name, moves with it. A track comes back as it is in another style, where a
note is already of the lower hand, and where no two notes sound together.

### Left hand

`left_hand(track, &bars, figure, &harmony)` of `chiff::arrange`, the module
behind the cargo feature `arrange`, makes up a left hand under a melody that has
none, on the piano, the harpsichord, the organ and the harp. It takes a track in a melody or a harmony, all of the upper
hand, and returns it with the notes of a lower hand added at the end of its
events:

```rust
// 4/4 at 120 beats a minute: a bar each 2 s, 8 of them.
let bars = Bars::new((0..=8).map(|i| Micros(i * 2_000_000)).collect(), 4);
let harmony = harmonize(&track, &bars, Key::new(0, Mode::Major))?;
let track = left_hand(track, &bars, Figure::Broken, &harmony)?;
let part = Part::track(&session, &improvise::expression(track, 0.5))?;
```

`Bars` says where each bar starts, and how many beats it has; in 6/8 two,
with `.division(3)`. An upbeat before the first is allowed.

**Chords.** `left_hand` plays the `Harmony` it is given, a key and chords, and
finds none itself. They are what the caller knows, what `harmonize` finds [for
the track](#chords-for-a-track), or what `chords` finds [for its
score](#chords-for-a-tune):

```rust
// D Dorian; D minor for 4 s, then C major seventh.
let harmony = Harmony::new(Key::new(2, Mode::Dorian), vec![
    (Micros(0), Chord::new(2, ChordKind::Minor)),
    (Micros(4_000_000), Chord::new(0, ChordKind::MajorSeventh)),
]);
```

Each chord lasts from its start to the next one's and changes on a beat: a beat
plays the one that sounds longest in it, the earlier of equals. One that ends
before the first chord gets no notes. A figure starts anew with each chord, each
bar, and each half of a bar of four beats or of 6/8. The key is read by
`MovingBass` alone. It is one for the whole track: where a song changes key,
pass the part in each key as a track of its own, with its bars; each then ends
on a held chord.

A hand that cannot be written, as on a flute, in bars out of order or where the
track has a lower hand, is a [`HandError`](errors.md#errors-of-a-hand).

A kind of chord has up to four notes: root, third, fifth and a sixth or a
seventh. `Broken` and `BassAndChords` play the sixth or seventh in place of the
octave, a hymn always has it, and `Held`, a triad struck at once, leaves it out.

**Figures**, among the common ones of the left hands in the songs of the
OpenScore Lieder Corpus: `Broken`, root, fifth, octave (or seventh) and tenth
and back, a note for each part of a beat, ringing on until the chord changes, as
under a pedal; `BassAndChords`, the root on the first beat and the chord on the
others; `Held`, a triad struck at once. `Hymn`, `MovingBass`, `OpenFifths` and
the three open ones, `OpenChords`, `Rising` and `StrongAndWeak`, are described
below. The last chord is always held. The lowest roots lie from D2
to C♯3, those of held triads from G2 to F♯3; a note less than a minor third
under the melody is left out. These choices are by judgement.

`Figure::usual(&instrument)` is `Hymn` for the organ, `MovingBass` for the
harpsichord, `StrongAndWeak` for the [folk
harp](instruments/harp.md#folk-harp), `OpenChords` for the concert harp and
`Broken` for the piano.
The instruments play the figures in their own ways, by judgement too: on the
organ, whose notes do not fade, a broken chord does not ring on and the bass
of `BassAndChords` lasts one beat; the harp rolls its chords, 28 ms from one
note to the next, and the harpsichord, 18 ms.

**Hymns.** `Hymn` spreads each chord over a bass, a tenor and an alto, each led
to the next by small steps. An organist plays the bass with the feet, so the
three may lie more than a hand apart. Each voice pays for each semitone it
moves, and the voices for lying low, high or far apart, for a chord without its
fifth or not over its root, and for parallel fifths and octaves; the cheapest
way through the piece is played. The costs are fitted to 172 hymns of the [Open
Hymnal Project](../CREDITS.md) (public domain). In 110
others, given the chord, the soprano and the voices before, it picks the same
three notes as the hymn in 50 of 100 chords, of 16 ways on average; taking the
nearest notes over the root would in 13. As many chords as in the hymns, 7 of
10, are over their roots, the first and the last nearly always. On the organ a
tenor or an alto that stays is held on, up to a minute. The voices sound alike,
each 8 dB under the melody, but not under an organ's
[moving voice](#a-voice-in-the-right-hand).

**Moving bass.** `MovingBass` is one line, as the left hand plays in 83 to 99 of
100 places in nine harpsichord pieces looked at: a note a beat, two on the last
beat of a bar and before the last chord, in a compound metre one for each
division. The likeliest line is searched: how likely a note is depends on its
place in the chord, the key and the register, and on how the line comes to it,
by step or leap, onward or back. The amounts are fitted to 23 of 52 harpsichord
pieces of the [Mutopia Project](../CREDITS.md) (CC0, no
fugues). In the other 29, given the chord and the line before, the likeliest key
is the composer's in 36 of 100 notes, of 32 keys; the nearest root in 24. Two
amounts, for going back and for stepping on, are set lower than fitted, as the
likeliest line of all otherwise steps twice as often as the pieces do. It rests
where the melody goes too low for it.

**Open fifths.** `OpenFifths` plays the root, the fifth and the octave one after
another and leaves the third out, the last chord included; a diminished chord
has its third instead of a fifth. The notes rise at the start of a chord, an
eighth apart, in a bar of three beats a beat apart; then a fifth or an octave
follows on each beat left. Both halves of a bar are one where the chord stays.
All ring on until the chord changes. The roots lie from D2 to C♯3, an octave
lower only where that stays on the folk harp's strings, from C2 on. Folk
harpists call the figure 1-5-8, and harp guides name it as the most common
accompaniment. It suits the instrument and its tunes: without a third it goes
with a tune in any mode, and nearly every fifth lies on strings tuned to one
key, so no lever is moved. No openly licensed folk harp arrangements were found
to fit it to: the figure and its rhythm are by judgement. In the 13 harp pieces
and studies of [HARPSET](https://doi.org/10.5281/zenodo.18282225) (Lucía Mena
García, 2026, CC BY 4.0), looked at but not fitted to, the left hand never
strikes two notes at once, and in 73 of the 91 bars it plays in it starts on its
lowest note.

**Open chords.** Three figures that leave room for the tune, made for harps:

- `OpenChords` strikes a chord where it changes and lets it ring: root, fifth and
  tenth, one after another, 60 ms apart. One that stays for more than four
  seconds is struck again with a bar. Where the tune holds a note, a figure rises
  through the chord to the tune's next note: root, second, third, fifth, octave
  and on, an eighth apart. It does so under notes of three quarters or more, from
  a quarter after them, and under a half note that ends a phrase, from an eighth
  after it.
- `Rising` plays close triads in the octave under the tune instead, and the figure
  from the start of the note held, in place of a chord.
- `StrongAndWeak` gives each bar, or each half of one of four beats, a strong
  beat and a weak one: the root, with fifth, octave and tenth rolled over it,
  35 ms apart, then fifth and octave together, softer, on the last beat.

In all three the bass falls on the beat and the others follow it, the root lies
from C2 to B2 where it is spread, and no third, second or tritone over the bass
lies below C3. The second is left out where it is not in the key. Against the
tune the bass of `StrongAndWeak` is at −5 dB, its chord at −7 and the weak one at
−9; the chords of the others are at −6 and the figure that rises at −7. An
instrument that sustains strikes each chord at once. `StrongAndWeak`, the bass on
the beat and the clear low register follow the advice of the harpist [Andrew
Lawrence-King](../CREDITS.md) for early harps; the rest is by judgement, and all
numbers are set by ear.

### Chords for a tune

`chords(&tune, key)` of `chiff::arrange` finds chords to accompany a tune in a key
the caller knows, for a caller that shows, strums or changes them:

```rust
// C E G E, G B D B, C in 4/4, 480 ticks to a quarter.
let keys = [60, 64, 67, 64, 67, 71, 74, 71, 60];
let notes = keys.into_iter().zip(0..);
let notes = notes.map(|(key, i)| TuneNote::new(key, i * 480, 480)).collect();
let found = chords(&Tune::new(notes, 480), Key::new(0, Mode::Major))?;
```

It reads the score, not a track: times are ticks, and a `Tune` holds what only a
score has, its metre and where that changes, its phrases, caesuras, and whether
it is chant. With the ticks as times, the chords are those a `Harmony`
takes, for both hands and in all four modes.

- **Which chords**: in major and minor all major and minor triads and three
  diminished ones, those outside the key seldom; a dominant, also of another
  chord, has its seventh where that is sung. In Dorian and Mixolydian six triads
  of the mode.
- **Where they change**: at the bar line, and at the half bar in 4/4, 2/2, 6/8
  and other bars with two halves of a dotted quarter note or more. An upbeat of
  at most half a bar has none.
- **How they are found**: each bar or half has the chord that is likeliest
  there, all others considered (a conditional random field): by how long each
  note sounds in it, its last note, those just before and just after it, by the
  chord before and the one after, and by how often the mode has each chord,
  first, last and anywhere. How well a note goes with a chord depends on its
  steps above the root and, in major and minor, on its degree of the scale, how
  well one chord follows another on the steps between their roots. Phrases are
  not looked at.
- **Chant** has no bars. After the accompaniments of the Solesmes tradition its
  chords are few and change only where a neume starts, rather between phrases;
  the other notes pass. In minor the chords of the raised seventh are left out.

`downbeat(&tune)` guesses the first bar line where the score does not say: the beat
or half of one within the first bar that puts long notes and the ends of phrases
on the strongest places, 0 if none is better than the start.

The tables are fitted to 542 songs of the OpenScore Lieder Corpus and 206 folk
tunes and older popular songs with chord symbols (all CC0; see
[credits](../CREDITS.md)) by [their recipe](../tuning/chords/README.md). In 112
other folk tunes, given the melody and the key, the chord is the one written in
70 % of the bars or halves in which something is sung, in 253 Lieder by other
composers in 51 % (always the tonic: 30 %). Much of the rest is taste, as many
chords go with a melody: 82 % of the time sung in the folk tunes is on a note of
the chord found, 79 % on one of the chord written.

How often Dorian and Mixolydian have each chord and how one follows another is
set by hand, as too few songs in them were at hand to fit to; so is all of chant.
Those weights come from Tontreffer's harmoniser; those of Mixolydian, and what a
change costs in a chant, are by ear.

### Chords for a track

`harmonize(&track, &bars, key)` finds the same chords where there is a track and
no score, and returns the `Harmony` for both hands:

```rust
let key = guess_key(&track, &bars)?; // where it is not known
let harmony = harmonize(&track, &bars, key)?;
```

It reads the melody as a `Tune` and gives it to `chords`: the track's lead, or
the highest notes where it has none, each until the next, at the nearest 24th of
a quarter note in its bar. So notes held into the next, chords under the melody
and a lower hand change nothing. A track says nothing of changes of metre,
caesuras or chant: with the score at hand, `chords` knows more. It takes any
instrument, also one that has no left hand.

`guess_key` gives the likeliest key, major or minor, never Dorian or Mixolydian,
by how long each note of the melody sounds in all and by the last one. It is
fitted to the same songs, and right in 229 of the 253 other Lieder and 104 of
the 112 other folk tunes, of which 5 are Dorian or Mixolydian; where it is wrong,
mostly a key with nearly the same notes.

### Right hand

Two functions of `chiff::arrange` add notes under the melody, in the hand that
plays it. `right_hand` makes a piano's tune fuller here and there, and
`right_hand_in` [adds a voice](#a-voice-in-the-right-hand) of its own, on the
piano, the harpsichord, the organ and the harp.

`right_hand(track, &bars, amount, &harmony)`
makes the tune itself fuller, on the piano: under many notes of the melody it
adds one or two that the same hand strikes with it. It comes before the left
hand:

```rust
let harmony = harmonize(&track, &bars, key)?;
let track = right_hand(track, &bars, 0.5, &harmony)?;
let track = left_hand(track, &bars, Figure::Broken, &harmony)?;
```

The melody stays as it is, the highest note and the loudest: the added ones are 9
dB softer or more, as under any [lead](#tracks-and-styles). They last as long as
its notes and lie 2 to 12 semitones under them, none below G3. `amount` is how
many, from 0, none, to 1, two under nearly every note. At a half it is about as
many as in the songs below.

The key and the chords are given as for the [left hand](#left-hand), the same to
both.

How many notes and which are fitted to 20 783 notes in 675 songs of the
OpenScore Lieder Corpus (CC0; see [credits](../CREDITS.md)),
those where the piano's right hand plays the singer's melody: a third stand
alone, four in ten have one note under them and the others two or more. They
have more on bars and beats, on long notes and on repeated ones, and stay with a
number for a while. Which notes go best is searched for the whole tune: notes of
the chord and of the key, thirds and sixths first, that move little or along
with the melody, without a row of fifths. In songs by composers it was not
fitted to, given the chord and the notes before, the likeliest single note is
the composer's in 52 of 100, where the nearest note of the chord is in 44; of
two notes both are in 53, the nearest in 42. The amounts are then fitted to all
songs. How much the place of a note and the number before it weigh is set by
hand, as the likeliest numbers of all otherwise hardly ever change.

Other instruments, and a track that already has a lower hand, are refused
([`HandError`](errors.md#errors-of-a-hand)).

#### A voice in the right hand

`right_hand_in(track, &bars, figure, &harmony)` adds one voice under the melody, as
`RightFigure` says:

- `SecondVoice`: a third or a sixth under each note, as in a duet; what
  `RightFigure::usual` gives for the organ and the harp. The piano
  has none: there it is `right_hand`.
- `MovingVoice`: runs on under the notes of the melody with a motif that returns, as
  the altos in the chorale preludes of Bach's Orgelbüchlein: up to four notes to a
  slow beat, two to a quick one, and it rests on the last note.
- `Suspensions`: a second voice that is held over into the next chord or note where
  that makes it a dissonance, and goes a step down to a consonance while the melody
  waits. It keeps to the rules in G. H. Stölzel's Kurzer und gründlicher Unterricht
  (about 1719 to 1749; Derek Remeš, Music Theory Online 26.3, 2020): against the
  bass the ninth goes to the octave and the fourth to the third, under the tune the
  second to the third, on the beat, with a consonance before; but the seventh of a
  dominant may be held over, too. How many there are depends on the chords and the
  tune: often one in four to eight beats, in some lines none.
- `LuteStyle`: usual on the harpsichord, whose strings die away. Where the melody
  holds, notes of the chord are struck after it one at a time and evenly, a quarter
  to half a second apart, three to twelve semitones under it, and held down, two at
  most, also into the next chord where it has them; where nothing would ring on, one
  is struck with the melody. Where the melody is quick, nothing is added between its
  notes. The last chord is broken once and rings. F. Couperin ends
  L'Art de toucher le clavecin (1716) by preferring "broken chords well under the
  hand, things in Lute style and syncopations" to long-sustained notes, and
  Frescobaldi (1615) has chords broken so that the instrument is not left empty
  (both after A. Dolmetsch, The Interpretation of the Music of the XVII and XVIII
  Centuries, 1915); C. P. E. Bach's Versuch, too, has slow notes filled out for that
  reason.

```rust
let harmony = harmonize(&track, &bars, key)?;
let track = right_hand_in(track, &bars, RightFigure::MovingVoice, &harmony)?;
let track = left_hand(track, &bars, Figure::Hymn, &harmony)?;
```

None goes below G3, and the best line is searched for the whole tune. The hymn of
the left hand stays clear of a note that is held over: the bass has the root, and
the tenor and the alto leave out the note it goes to.

The voice is 4 dB softer than the melody, but as loud on the harpsichord, where one
hand on one manual has no softer touch. On the organ a moving voice is as loud, and
a hymn under it, too, its bass 3.5 dB louder, so that all voices sing alike as on one
manual; play both hands with the same stops for it. Under anything else the hymn is
8 dB softer.

The motifs, distances and moves of the moving voice are counted in ten of those
preludes (public domain; see [credits](../CREDITS.md)) by
[their recipe](../tuning/right-hand/README.md); the rest is set by hand, in the same
place.

Ornaments go on the melody, not on the voice: improvise them after both hands.

Through C, Dart and JavaScript a track asks for either with
[`"right_hand"`](c-interface.md#sessions-and-tracks), the voice by its `figure`; C and Dart also return the
notes alone ([the arrangement](c-interface.md#the-arrangement)).

### The piano's pedal

`Track::pedal` says when the sustaining pedal is down, each span from and
to; only the piano has one, on other instruments it changes nothing.

- A note let go while the pedal is down is held to where it comes up, at
  most to the next stroke of its key and to the end of the track's
  fade-out. It ends there as any note, by `Track::note_end`.
- A note that sounds with the pedal down for at least half its time is
  played with `PianoPedal::Down`, a clip of its own; the others as they
  are.
- The pedal comes up between two spans that touch: give `(0, 2)` and
  `(2, 4)` seconds to change it at 2 s with the harmony. Overlapping ones
  are one, one that ends before it starts is none.
- A note whose written end is where a span starts is let go before it.

What lies between, a pedal pressed or lifted halfway, is
[to do](roadmap.md#later-versions).

### Expression

`improvise::expression(track, strength)` is a step of its own before the
planner: it takes a track and returns it with an expression a player might
add unasked, as the gains and, where the instrument has one, the emphases of
its notes and chords. Nothing else changes, and the planner treats the result
as any other track, so a caller can look at it, change it or leave it out:

```rust
let track = improvise::expression(track, 0.5);
let part = Part::track(&session, &track)?;
```

Through C, a track's `"expression": "improvised"`, or
`{"improvised": {"strength": 0.8}}`, does both at once, and its `"left_hand"`
finds or makes up the left hand before
([sessions and tracks](c-interface.md#sessions-and-tracks)).

`improvise::emphasis_for(gain_db)` is the emphasis it gives a note it plays so
much louder, for a caller that knows how strongly notes were struck.

It reads the notes alone, so a song without a single dynamic mark gets it
too; on a track with dynamics it comes on top, and applied twice it is added
twice. The same track and seed give the same result. It shapes a melody and a
harmony on every instrument but the organ and the harpsichord, whose keys sound
as loud however they are struck; their tracks, and those of other styles, come
back as they are.

`strength` is the share of the amounts below, from 0, the track as it is, to
1, plain to hear. The amounts are set by judgement; at 0.5 a piano's high
notes stand out about as much as pianists have them, the phrases more. The
voice's are set after recordings of a choir and a quartet
([credits](../CREDITS.md)), its high notes too at 0.5 about as singers have
them. More than 1 counts as 1, less than 0 and NaN as 0.

Each event's `gain_db` changes by the sum of these times the strength, here
for the piano:

- **Phrases.** The melody line (in a harmony the given line, else the
  highest note of the upper hand, without a note that lies under higher ones for as
  long as it lasts) is cut at rests of 250 ms or more. A
  part that lasts over 9 s is cut again where time, pitch and rests change
  most (Cambouropoulos 2001), rather near its middle, never into fewer than
  4 notes; each phrase in the same way into parts of 4.5 s or less. A phrase
  of 4 notes or more is an arch for all notes under it: from -1 dB up to
  +0.5 dB at its highest note (at 40 to 75 % of its time) and down to
  -1.5 dB. So is each part, on top: from -2.5 dB up to +1 dB and down to
  -2 dB.
- **Melody notes** gain 4 dB for each octave above the notes around them, the
  mean of the whole line's mean key and that of the part, at most 3 dB; lower
  ones lose as much.
- **The lower hand** is 4.5 dB softer where the track has a lead, but for
  notes of the given line, and gains 2.5 dB for each octave above the mean of
  its notes within 2 s, at most 2.5 dB; lower ones lose as much.
- **Following**: notes not of the melody swell with it, by the mean of what
  its notes within 1.5 s gain for their pitch.
- **Accents**: 85 % of what the planner adds for an event's weight is taken
  back, as pianists play a downbeat hardly louder.
- **Chance**: up to 1 dB either way, drawn from the track's seed, the
  start and the pitch, whatever the track's `Variation`.

Players of other instruments do more or less of it. The boosts of high notes,
the lower hand's too, are times the share below, and phrases have other
levels at their start, their peak and their end, their parts' on top:

| Instrument | High notes | Phrases, dB | Parts, dB |
|---|---|---|---|
| Piano, plain tone | 1 | -1, 0.5, -1.5 | -2.5, 1, -2 |
| Voice | 5 | 0, 0, -2 | 0, 0, 0 |
| Flute | 0.5 | 0, 0, -1 | 0, 0, -2 |
| Clarinet | 0.3 | 0, 0, -1 | 0, 0, -2 |
| Guitar, harp | 0 | 0, 0, -1 | 0, 0, -2 |

An event's [emphasis](articulation.md#emphasis) follows the gain it ends up
with, but for the accents, from −1 at 9.5 dB below 0 dB to 1 at 6 dB above,
in steps of 0.25, its own added and the sum held to −1 to 1: louder notes are
also played more strongly. The track's gain, the accents and the levels in a
chord, which the planner adds later, do not count. This is only for an
instrument that has an emphasis, the piano and the guitar; on others emphases
stay as they are.

A chord event counts as its highest note, by the upper hand. In a harmony,
times here are written times, divided by `Track::tempo_factor`, but the 9 s.

### Ornaments

`play_ornaments(track, &signs, scale)` plays ornaments on notes of a melody or a
harmony, each given with its event's place in the track; one that
cannot be played there leaves its note as written.
`ornaments(&track, &bars, style, amount)` of `chiff::arrange` returns
such a list of its own, which a caller can also change or print as signs:

```rust
let rubato = improvise::rubato(&track, 0.5);
let style = OrnamentStyle::usual(&track.instrument);
let signs = ornaments(&track, &bars, style, 0.33);
let track = play_ornaments(improvise::expression(track, 0.5), &signs, None);
let part = Part::track(&session, &rubato.apply(track))?;
```

They come after the left hand and the expression, and a rubato is made up
before, as the short notes would be taken for the melody's own.

| `Ornament` | Played | Shortest note |
|---|---|---|
| `Trill` | above and note in turn for up to half its length, at most 12, then held; on a note under 350 ms note, above, note | 210 ms |
| `Mordent` | note, below, note | 210 ms, on the harp 190 ms |
| `Turn` | above, note, below, note | 350 ms |
| `Cut` | above, note | 135 ms |
| `Strike` | below, note | 135 ms |
| `Roll` | note, above, note, below, note, in thirds; under 405 ms from the first above on, under 270 ms a cut | 135 ms |
| `Shake` | note, above, note, above, then held | 400 ms |
| `ShortShake` | note, above, then held | 190 ms |
| `StrikeUp` | below, note, below, then held | 280 ms |
| `LeanAbove`, `LeanBelow` | above or below for half the note, two thirds of a dotted one, then the note, 5 dB softer | 90 ms |
| `SecondVoice(s)` | with the note one `s` semitones below it | any |
| `RolledChord([s, …])` | up to three notes so far below it, from the lowest up, 22 ms apart, just before the note | any |
| `FallingChord([s, …])` | the note, then such notes from the highest down, 45 ms apart | 68 ms a note |

They fill the time of the note, from its start on, but for a rolled chord. A short note of a cut, a
strike or a roll lasts 45 ms, one of the others 70 ms, both 90 ms on the
voice, which glides from note to note, and at least 5 ms more than the notes
of a chord of a harmony may lie apart. On the harp each lasts up to 100 ms
where the note leaves room, and its string is stopped as the next speaks, as
every string let go. That is about what the graces of the Irish harp take that
Bill Taylor and Simon Chadwick play on
[earlygaelicharp.info](https://www.earlygaelicharp.info/Irish_Terms/) after
Bunting (1840), who says which strings are stopped: at the slow pace of a
demonstration, the quickest short note lasts 100 ms and the others mostly 120
to 230 ms, and each is 10 dB down 10 to 50 ms after the next sounds. They were
timed to check these round values, not fitted. The notes added are 3 dB
softer, but for the first of a trill and a turn. On the harp they are as loud
as the note: in the same demonstrations the short notes lie mostly between 6
dB below the last of their ornament and 4 dB above it, the median even with
it, that of the quickest 3 dB above. The note above or below is the next of
the `scale`, which says of each of the twelve pitch classes, from C to B, whether
it belongs; `Key::scale` of `chiff::arrange` gives that of a key, in minor with the
minor seventh alone. Without a scale it is a semitone or
a tone away, whichever the track sounds more, so it fits any mode; for a note
the tune leaves out its fifths decide. A cut on a note that the melody steps
down to takes the next higher instead, as the note above has just sounded. An
ornament that finds its note too short leaves it as it is.

A shake, a short one, striking up and the harp's mordent go from loud to soft and
from slow to fast, the first note on the beat and as loud as the note written. On
a note of 900 ms a shake's last 115, 85, 70 and 60 ms, at 0, −2, −3 and −4.5 dB,
and the note is then held at −4 dB; on a longer note they are slower, by up to
half, on a shorter one quicker, by up to a fifth. At least a third of the note's
time is left for it to be held. That is the advice of the harpist
[Andrew Lawrence-King](../CREDITS.md); the numbers were set by ear.

The notes of a second voice and of a rolled chord are 5 dB softer than the note,
those of a falling chord 4 to 5 dB, also under a lead, whose chords the planner
would else play softer still. A melody with them becomes a harmony of
`Lead::Equal`. On an instrument of one note at a time they are not played. A
rolled chord comes up to 66 ms before the beat, so that the tune stays in time;
at the start of a track, where there is no time before, the note comes as much
later. Every other ornament starts on the beat.

`ornaments` adds more or fewer by `amount`, 0 to 1, never on two notes
in a row but in the style of a harpist, each drawn from the track's seed, the note's start and its pitch, so a
repeat of a tune is ornamented a little differently, and in the style of a
harpist more, and otherwise than before.

- **`Classical`**, trills and mordents. How likely each is depends on the note's
  length in beats, its place in the bar and how the melody comes to it and goes
  on, fitted to 1016 trill and 118 mordent signs among 160 883 notes of
  18th-century scores of the [Mutopia Project](../CREDITS.md)
  (CC0). A trill is likeliest on a dotted note on a beat with a step down after
  it. Fitted to half of the composers and tried on the others, it ranks a note
  with a trill above one without in 83 of 100 pairs. At an amount of 0.5 the
  odds are 4.5 times those of the scores, which count the notes of every part:
  by judgement. A left hand gets some too where it has a line of its own, one
  note at a time and at least one move in five a step, as `Figure::MovingBass`:
  at 0.34 times the odds. In the keyboard pieces of the same scores the notes
  below G3 have 93 ornaments and would have 272 if they had them as often as the
  notes from E4 on of the same lengths. Chords, whole or broken, get none, and
  both hands never have one at once.
- **`Folk`**, cuts, strikes and rolls, as in Irish music. At 0.5 a dance
  tune has about as many as Irish flute players add, by counts published on the
  recordings of ITM-Flute-99: in 79 of them, of 15 310 notes, 15 % were cut and
  4 % struck; those of six players had about 6 % rolled; most of the short notes
  last 30 to 70 ms (Köküer, Ali-MacLachlan, Jančovič and others, among them
  *Curating and annotating a collection of traditional Irish flute recordings to
  facilitate stylistic analysis*). The recordings themselves, without a
  licence, were not used. Where they go is by judgement: cuts on beats and
  between notes of one pitch, strikes after a note above and never after a
  step up, rolls on beats held for a beat or more.
- **`Harp`**, the style of both harps: shakes, notes struck up to or leaned on,
  mordents, second voices and chords. What goes where follows what
  [Andrew Lawrence-King](../CREDITS.md) advises for Irish and 18th-century
  music: a phrase closes with a shake, on the note above its last or the one
  below, and a longer note has a longer one; a long last note reached from below
  is struck up to; one leans on a long note after a shorter one, for half of it; and
  few and short ornaments suit a modern harp. The last chord may fall from the
  top down, as Bunting (1840) describes.

  Pass the whole song as one track. Where its phrases end need not be said: each
  note sounds more or less like an ending, by how long it is until the next
  beside the longest nearby, more on a strong beat and on a note of the tonic's
  chord, and least at the start of the tune. An ornament that closes a phrase, or
  opens the next, is cheaper the more it does.

  Every ornament has a cost on every note and one after another, and the cheapest
  way through the tune is played. An ornament costs more the more of its kind were
  played just before, which fades over about 8 s, so that phrases differ. Where at
  least eight notes come again with the same pitches and rhythm, the first time is
  a little plainer and the later ones richer, and the ornament of the time before
  costs more on the same note. A closing note without a shake costs too; two
  quick ornaments in a row cost much; none quick goes on a note under 300 ms or
  one played again. The seed moves each cost, enough that another seed gives
  other ornaments. The costs were set by judgement and by ear on folk songs, not
  fitted. `amount` is the price of each ornament: at 0.25 a phrase of those songs
  had 1.2, 15 % of its notes, at 0.33 it had 1.5, at 0.5 2.2, at 0.75 3.6 and at 1
  4.9, 60 % of its notes. 0.33 is recommended, and the default in JSON; the other
  styles have 0.5 there.

  Second voices and chords take the notes of the harmony: that given to
  `ornaments_over`, else one found as by `guess_key` and `harmonize`. A phrase
  alone hardly tells its key, so give the harmony where it is known. A
  note of a chord that is not of the key and not in the tune is left out. Second
  voices are 3 to 9 semitones below the note, chords only where the track is the
  melody alone, as a left hand has its own. Notes are leaned on only over a left
  hand, as without a chord to rub against they sound wrong, and not where the tune
  ends a phrase on the tonic, which would come late.

### Rubato

`improvise::rubato(&track, style)` is the timing that goes with it, with a
strength of its own, so that either can be had without the other. It returns
a `Rubato`, a map from written to played times: made from one track, applied
to every track that shares its beat.

```rust
let rubato = improvise::rubato(&piano, 0.5);
let piano = rubato.apply(improvise::expression(piano, 0.5));
let claves = rubato.apply(claves);
let cursor = rubato.at(time);
```

`Rubato::apply` moves the starts and ends of events, a given lead, the pedal,
the sections and the fade-out. Notes starting together as a chord of a harmony
keep their distances. Expression comes first, as it reads the written times.

`strength` goes from 0, none, to 1, much, as a pianist takes who takes a
lot. At 1:

- **Arrivals.** Where a note of the melody is over 1.4 times as long as the
  one before, from start to start, up to 300 ms before it are longer by up to
  49 %, up to 250 ms after it by up to 13 %. In full after 2.5 s since the
  last arrival, a tenth right after it; in full on a metric weight of 1, a
  fifth on one of 0.3 or less, and at three fifths each in a track without
  weights; by chance a fifth more or less, drawn from the track's seed and
  the start. A downbeat the melody runs over is not held back.
- **Phrases**, those of the expression, slow down by up to 13 % within the
  last second.
- **The start** is slower by up to 42 % within the first 500 ms, **the end**
  by up to another 49 % within the last second.
- **Melody first.** Where notes of a harmony with a lead are struck
  together, that of the melody comes 16 ms before the others.

A phrase makes up for its stretches evenly, so that the next starts at its
written time and nothing drifts; only the end comes late. The amounts are set
by judgement.

`style` is the strength alone or a `RubatoStyle` with more to choose:

```rust
let style = RubatoStyle::new(0.5)
    .slow_ending(false)
    .melody_lead(Micros(20_000));
let rubato = improvise::rubato(&piano, style);
```

- `slow_ending(false)` is for a part of a piece or one that is repeated: it
  ends at its written time.
- `melody_lead` is how much earlier the melody comes, whatever the strength,
  from 0, none, to 30 ms, in a harmony played faster than written
  (`Track::tempo_factor`) that much less; without it, 16 ms times the
  strength. `Rubato::apply` finds the melody of each track it plays;
  `Rubato::at` knows nothing of it.

`cargo run --release -p chiff --example piano_expression -- DIR` renders
four short pieces without either, with each and with both.

### Fixtures

`crates/chiff/fixtures/mix.txt` holds placements, clips and the
samples the formula gives, for the mixer to be checked
against: `case` (name, length, the track's fade), `layer` (f32 bits),
`place` (clip, at, skip as a sample or `rising:from:within`, count,
fade-out, gain and level as f64 bits, glides as `at:over:to-bits`,
`goes_on` as `clip:from:over`),
`span` (from, to and the samples). The mixer matches them whole and by
stretches.

`crates/chiff/fixtures/planner.txt` holds tracks and what is planned for
them: guitar strums, notes and chords with the Hz and gains of their clips;
melodies and harmonies on the flute, the clarinet and the other melody
instruments with each clip, by Hz and attack share, and each placement:
where, how long and how loud it sounds, where it is read from and its
glides. `crates/chiff-organ/tests/planner.txt` (CC BY-SA 4.0) holds the
organ's: notes, melodies with and without weights in each touch, a meantone
table, harmonies of one hand and of two.

A melody on the organ without weights or sections, mixed by the formula,
is level 1's `Run` of the same notes, each step on its key, bit for bit
(legato and detached, repeats, rests, keys past the compass, A4 =
415 Hz, a twelve-offset table, a note held to the 60 s render), up to where
the plan ends with its last sound, but:

- the run holds a loud mix to its peak limit (−1 dBFS), the plan leaves
  that to the timeline: a mix peaking above it differs;
- `Variation::PerSound` gives each sound its own seed, which a `Run`,
  drawing all its notes from one seed, does not match: only
  `Variation::Same` does.

A melody on the flute or the clarinet mixed by the formula is level 1's
`Run` of the same notes, bit for bit, but:

- on the flute below 65 Hz (see "Longer renders of an id").

The peak limit of the first deviation above holds here too, and for a
melody on the voice, which is else level 1's `Run` of the same notes, bit
for bit.

Known limits of this version:

- `Join::Slur` stays `Unsupported` in a melody (the owner's decision); a
  melody slurs where `Join::Auto` chooses to.
- Notes of a melody that overlap or start together are an
  `InvalidEvent`: chords and voices are `Style::Harmony`'s.
- In a harmony, `Join::Slur` is `Unsupported`; `Join::Onset` on the
  flute and the clarinet sets a note's attack, and such a note is never
  slurred into. Notes of one pitch and start merged into one keep the
  first one's gain and seed.
- Whether a tongued note's start goes on is decided for its pitch,
  attack and seed together, by the longest of their notes, as the runs
  do; a note of them that ends before the crossfade has no placement of
  the clip of its own attack.
- The 59.92 s cap is tested on what a note reads from its clip, not on
  how long it is held: a slurred flute note held about 59.9 s may be
  capped, and so skip its slur's fade-out.

Later steps: level 1's `Run` rendered through a plan and the formula,
a step of its own.

Known deviations from the app, kept:

- The app's cut fades one sample later than the formula, so the two
  differ in the release fade only.
- The app's `LayersMixer` rounds each clip times its gain to f32
  before adding it; the formula rounds each sum only: 1 ulp apart
  (−138.5 dBFS) on a piano chord with help.
- The app reads an organ note's break-back and reeds' levels at the key
  nearest its pitch at A4 = 440 Hz, the planner at its written key: the
  same within 50 cents of equal temperament at 440 Hz; elsewhere (A4 =
  415 or 480 Hz, say) a rank of the break keys (67, 72, 73, 79, 84) and
  the compass's edges sounds an octave apart, until the app sends the
  key.
- The app renders a note's clip on the
  harpsichord and the flute for 1.6 s, on the other instruments for
  1.5 s, a note sounding longer in whole seconds, and reads a note
  sounding into the last 80 ms of it from the clip's coda; the planner
  holds the clip to the note's last sample and renders the coda after
  it.
- The app renders the plain tone and the clarinet
  for 1.5 s, a note sounding longer in whole seconds; the planner
  renders them for their length, so their notes differ from the app's
  throughout. The table above shows how much against 20 s renders, a
  stand-in for the app's 1.5 s ones: the clarinet up to −8 dBFS at
  200 ms, the plain tone up to −41 dBFS at 0.5 s.
