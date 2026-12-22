# The planner

## How to use

A track is one performer's notes over time, the planner's input; a clip
is one distinct sound, rendered once and placed many times, its output.
Notes that sound alike share a clip: by default (`Variation::Same`),
or on an instrument without a seed, a track's repeated note is one clip,
placed twice.

A harp playing C4, D4 and C4 again, each 400 ms, from 0, 0.5 and 1 s:

1. `Session::new(48_000)` gives a session at 48 kHz, A4 at 440 Hz, in
   equal temperament.
2. `Track::new(Instrument::Harp(Harp::default()), Style::Strums,
   events)`, the events three `Event::Note`s of
   `TrackNote::new(Pitch::Key(60), start, length)` (62 for D4), is the
   track.
3. `session.plan(&track)` gives a `Plan` of two clips, C4 and D4, each
   to be rendered 580 ms long (27 840 samples), and three placements:
   clip 0 at sample 0, clip 1 at 24 000 and clip 0 again at 48 000,
   each 19 200 samples (400 ms) at gain 1, its last 1 920 (40 ms) faded
   out.
4. Each clip is named by `Clip::id`: render it once with
   `session.renderer().render_clip(clip)`, or take a kept render of
   that id.
5. Mix the placements by the formula of `Plan` into a buffer of
   `plan.samples()`, 67 200 samples (1.4 s): each adds its clip's
   samples from its `skip` on, `count` of them, times its gain, level
   and fade. Mix each track apart, then add the tracks.

A flute playing D5, then C5 twice, each 500 ms, one after another from
0, 0.5 and 1 s, is `Style::Melody` of the same events on
`Instrument::Flute(Flute::default())`. The flute plays a melody as its
runs: the first note with its own attack, the two that follow closely
tongued, quicker, each the start of a note alone, so the repeated C5 is
again one clip placed twice. Two clips: D5 of its own attack,
rendered 580 ms and 70 ms of the flute's breath after it, 31 200
samples; the start alone of C5, tongued at 0.45 of the flute's attack,
550 ms, 26 400 samples, its id ending in `-t3fdccccccccccccd-start-s0`.
Three placements, at samples 0, 24 000 and 48 000, each 24 000 samples
(500 ms) at gain 1, its last 2 400 (50 ms) faded out.

The rustdoc of `Session` holds both examples as code, run by
`cargo test`.

Level 2 of chiff, first stage: a `Session` plans a piece's `Track`s into
`Plan`s. A plan lists the level-1 sounds it needs (its clips) and
where each sounds (its placements); the caller renders or fetches the
clips by id and mixes the placements by one formula. Planning renders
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

`Session::plan_all` plans the tracks of one piece together, on one time
axis from 0, one plan per track; `Session::plan` plans one track alone.
A key's Hz is found inside planning only, the same in every track;
`Pitch::Exact` is a key and cents off equal temperament, never
retuned.

## Tracks and styles

A `Track` is one performer's events (`TrackNote`s and `TrackChord`s,
times in µs, in any order) on one instrument, in one style. This
version plans three:

- `Style::Single`: one note or chord on its own (no event: silence).
  A chord sounds as level 1 plays it on the harp and the guitar, and as
  notes struck together (or at the offsets of `Spread::Offsets`, each
  held to the chord's end) elsewhere, an accent's boost on every note
  of the accented pitch.
- `Style::Strums`: chords as strokes, on the harp and the guitar; a
  note is a stroke of one string.
- `Style::Melody`: notes one after another, in the order they start,
  on the plain tone, the piano, the harp, the harpsichord, the guitar,
  the flute, the clarinet and the organ (see the rules below). A chord, or
  a note starting before the one before it ends, is an `InvalidEvent`
  there.
- `Style::Part`: one line of notes as written, a part of a song, on
  the flute and the clarinet (see the rules below). Notes may overlap;
  a chord, or a note starting within 30 ms of the one before (scaled by
  `time_scale`), is an `InvalidEvent` there.

A note's `join` is `Join::Auto` (its instrument's own attack, or in a
melody on the flute and the clarinet the attack their runs choose); on the
flute and the clarinet `Join::Onset` starts it with that onset, a
tongued one as level 1's `Onset::Tongued`, its attack fraction in
its clip's id. `Join::Slur` is `Unsupported` in every style for now
(a melody slurs where `Join::Auto` chooses to), as is any join but
`Auto` on other instruments but the organ, which plays
`Join::Onset(Onset::Natural)` as `Auto`, as its runs do.

On the organ, each note is played on its written key (`Note::key`):
`Pitch::Key(k)` on k, `Pitch::Exact` on its key whatever its cents.
The key decides the compass's edges, the ranks' break-back and the
reeds' levels; the Hz, the session's, everything else
([organ](instruments/organ.md#keys)). A note is refused only where
every drawn rank would be silent at the rate: `InvalidPitch` at its
event, as level 1 refuses it, not for a key outside F1 to C7.

A track is checked in a fixed order: the session; whether the instrument
plays the style (`Unsupported`, before the events, which mean nothing
without it); a part's time scale; each event in its order in `events`;
then the track as a whole (the flute's vibrato, the track's gain).

`Style::Harmony` is `Unsupported` on every instrument for now, as is
any track on the claves or the metronome, and on the voice, as is
`Style::Strums` on every instrument but the harp and the guitar.
`Track::sections` and the weights of chords are kept for those styles
and do not change a plan yet; a note's weight accents it in a melody
and a part. `Track::time_scale` counts a part's gaps and chord window
in written time; other styles ignore it.

## Clips and ids

A clip is a level-1 note or chord at note loudness. Its `ClipId`
holds what its samples depend on, its length aside: the id's format
(`k1`), the instrument and its options (the guitar's strings and
attack, the flute's kind and the bits of its vibrato), the model's
`revision`, the sample rate, the kind of sound, the bits of each Hz, a
chord's accent, direction and spread, and the seed where the model uses
one (not on the plain tone or the harp), and a note's tongued onset
(none at an attack fraction of 1, which sounds as `Onset::Natural`)
and, for the start alone of a tongued note in a melody, `start`. On the
organ, whose every sample depends on its length from the start, the id
also holds the registration (its stops as bits), the note's key
(clamped to F1 to C7, as the organ reads it) and its length to render
(`organ_06`, `-k73`, `-l1500000`), so that two clips of one id are
the same length; `touch` changes no note and is not in it.
Fields are apart by `-`, which none holds: two ids never print
alike. `ClipId::as_str` gives the id in ASCII letters, digits, `-`
and `_`; a chord's id grows with its notes and may be longer than the
255 bytes many file systems take for a file's name, so a caller naming
files by ids shortens long ones (by a hash, say). A plan lists each id
once, in the order of its first use.

A clip is rendered as long as its plan's longest use of it needs:
that note's held length (up to where `Track::fade_out_at` cuts it) and
a coda of 80 ms (the plain tone's 20 ms), at least the fade-out at the
end of every render (80 ms; the plain tone's 20 ms, the clarinet's
60 ms), and at least 580 ms but on the plain tone and the clarinet,
which are rendered for their own length (a clarinet note of its own
attack in a melody as its runs render it: 1.5 s, a longer one in whole
seconds); at most 20 s. Its placements
cut each note where it ends and fade it there, so the coda is not
heard. The organ is rendered as Tontreffer and its runs render it: 1.5 s,
a note sounding longer in whole seconds, at most 20 s; a clip of one id
is never lengthened.

A clip is never longer than level 1's longest note, 20 s. A note held
into the coda before it (held over 19.92 s; the plain tone, whose coda
is 20 ms, over 19.98 s) sounds to the clip's end instead, up to its
coda longer than held, faded by the clip's own fade-out alone, not by
the release; a note held over 20 s is `InvalidLength` at its event.

`Clip::keep` marks the clips worth keeping: notes of the piano, the
harpsichord and the flute.

### Longer renders of an id

A clip rendered longer is bit-equal to a shorter one of the same id
up to the shorter one's coda, so a caller may serve a shorter clip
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
| Organ | not applicable: the id holds the length |
| Clarinet | never: differences up to −8 dBFS at 200 ms, −15 dBFS at 0.5 s, −37 dBFS at 1 s, −43 dBFS at 1.6 s, −54 dBFS at 5 s, against 20 s |

Below those lengths a render's level is measured over the loudest 400 ms
it has, so a shorter render comes out louder: a 300 ms strum by 0.27 dB,
a 300 ms piano note by 0.13 dB, up to −17 dBFS in difference at 100 ms.
So the planner renders every clip for at least 580 ms, the harp's
length: from there the guarantee holds on every instrument but the
plain tone and the clarinet, whose levels are measured over their
whole render; they are rendered for their own length. Below its range
(under 65 Hz) the flute's renders differ at every length measured (up
to −29 dBFS at 800 ms).
`renders_of_an_id_agree_up_to_the_shorter_coda` checks 580 ms of each
instrument (the flute also tongued) against 1.6 s, at 82.4 and 110 Hz
at 48 kHz and 440 Hz at 44.1 kHz, not the whole table.

## Placements and the mix

A `Placement` places one clip once: from the plan's sample `at`, read
from `skip`, `count` samples at most, at `gain` (event, track and rules
in one, linear), at `level` gliding by `glides`, its last `fade_out`
samples faded by a raised cosine. Where it has `goes_on`, it reads its
clip going on as another: the two crossfade by raised cosines over
`over` samples from `from`, summed before rounding to f32. The track's
`TrackFade` fades its sum.
The formula is in the rustdoc of `Plan`.

Placements are in the order they are mixed, by `at`, events with equal
starts in their order in the track. `Plan::placements_in(range)` gives
those that may sound in a stretch, from the first that ends after its
start to the last that starts before its end: mixed alone, they give
the stretch bit for bit as the whole does.

The rules of this version:

- A note or chord alone fades out over the last 80 ms of its length on
  the piano, the harp, the harpsichord, the guitar and the organ, else
  the last 50 ms (Tontreffer's `legatoRelease`, `sequenceRelease`).
- A stroke fades out over its last 40 ms, right into the next stroke.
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
  by a glide while the note before fades out; one that goes on is read
  from its entry itself (`Skip::At`). A note fades out over 50 ms where it ends.
- A melody on the organ follows the rules of its runs, the same code
  (`organ::run::plan`): a gap between notes is a rest; with
  `OrganTouch::Legato` a note is held 80 ms into the next of another
  pitch, as a pipe speaks on, and to its end before a rest and as the
  last; with `OrganTouch::Detached` for 0.8 of its length, at most as
  long as legato; before a repeat of its pitch and key (right after it)
  it stops by half its length, at most the melody's unit of value and
  1 s, sounding at least 50 ms (Dupré). Each pitch, key and seed is one
  clip, rendered as long as its longest note sounds, as the runs render
  it; each note is cut where it stops and faded out over its last 80 ms.
- A part (Tontreffer's `TrackRequest` of one line) phrases its notes
  as written, where a melody phrases them as the app's phrases: in a
  melody a note sounds to its end, a gap is a rest, a note is slurred
  only where it starts right at the end of the one before and tongued
  closely only without a rest before it; in a part a note sounds 50 ms
  past its end, up to the next start, fading out over the time to it,
  at least 10 ms, over 50 ms before a rest and where a repeat of its
  pitch cuts it (at the repeat's start); a note up to 15 ms after the
  end of the one before is slurred as in a melody (either shorter than
  120 ms), and one under 250 ms after it, overlaps too, is tongued
  closely. The 15 and 250 ms are written times, multiplied by
  `time_scale` and rounded to the µs; the slur limit and the 50 ms are
  not. Its accent is the placement's `level`, which a slurred note
  glides to, where a melody's is in its `gain`.
- A melody on the other instruments (Tontreffer's `SequenceRequest`):
  each note is held to its end, on the piano, the harp, the harpsichord
  and the guitar 60 ms into the next note (`legatoOverlap`) and through
  a rest up to the next note; right before a repeat of its pitch it
  stops 50 ms early, a quarter of its length where that is at most
  100 ms; through a rest up to a repeat, 50 ms before it, whatever its
  length; faded out by its release. A note that so sounds no sample
  has no placement.
- `Track::fade_out_at`: the track fades out linearly over 2 s and ends
  there; sounds after it are dropped, those over it cut, their clips
  rendered only as long as they then sound (a 5 s plain tone faded out
  from 0: 2.02 s; an organ note by its own rule, 1.5 s at least). An
  organ note so cut sounds unlike the same note without the fade, as
  the organ's samples depend on the length rendered, which its clip's
  id holds.
- Gains: the event's and the track's, in dB, at most 48 dB; the
  accent's boost on struck chords.
- Accents by weight, in a melody (Tontreffer's `accentGain`): a note's
  gain times +2 dB at weight 1 (a downbeat), +0.85 dB at 0.5, 0 dB at
  0.3 (a beat), −1.5 dB at 0.15, down to −2 dB, by the log of the
  weight between; on the plain tone, the piano, the harp, the guitar,
  the flute and the clarinet. The harpsichord accents by time instead
  (Tontreffer's agogic accents): in a melody of more than one note, or
  of one starting after 0 (a rest before it), a note of weight 1
  starts a sixth of its length late, at most 30 ms; from 0.5 to below
  1 it stops at its end at the latest (no ring into the next); below
  0.5 it is held 82 % of its length (from 0.3), 65 % (from 0.15) or
  58 %, at least 50 ms, never longer than it would be. A melody can
  hold no rest after its last note: one note alone at 0 starts on
  time, where the app delays it before a rest.
  A note's weight is 0.3 unless given: no accent on the instruments
  that accent by loudness, held 82 % on the harpsichord. Weight 0 is
  −2 dB, and held 58 % on the harpsichord, as in the app. The organ is
  never accented by loudness.
- `Variation::Same` gives every sound the track's seed;
  `Variation::PerSound` a seed from the track's seed, the sound's start
  and its pitches (SplitMix64), so a note inserted elsewhere changes no
  other. The plain tone and the harp ignore the seed:
  their sounds alike stay one clip.

### Fixtures for mixers

`crates/chiff/fixtures/mix.txt` holds placements, clips and the
samples the formula gives, for any caller's mixer to be checked
against: `case` (name, length, the track's fade), `layer` (f32 bits),
`place` (clip, at, skip as a sample or `rising:from:within`, count,
fade-out, gain and level as f64 bits, glides as `at:over:to-bits`,
`goes_on` as `clip:from:over`),
`span` (from, to and the samples). Tontreffer's `NotesMixer` wrote
them; chiff's reference mixer (tests only) matches them whole and by
stretches.

`crates/chiff/fixtures/planner.txt` holds Tontreffer's guitar strums,
notes and chords, the Hz and gains of their clips and their mix:
chiff's plans of the same events, mixed by the formula, match the strums
whole and the notes and chords up to their release fade. It also holds
melodies as the app sends them (`SequenceRequest`: phrases of the
built-in songs, fast and slow, one with chords, and notes after a rest)
on the flute, the clarinet and the other melody instruments, and parts
(`TrackRequest`) on the flute and the clarinet: of a song at two
speeds and fading out, and of gaps, repeats, overlaps and slurs, on the
flute at three speeds. For each note they hold its layer, by Hz and
attack share, and its placement: where, how long and how loud it
sounds, where it is read from and its glides; chiff's plans match them.

`crates/chiff-organ/tests/planner.txt` (CC BY-SA 4.0, renders of its
stops) holds Tontreffer's organ notes alone and melodies at A4 = 440 Hz,
five registrations, legato and detached, a repeat, rests, the keys F1
and C7, a meantone table: chiff's plans of the same events, mixed by
the formula, match the melodies whole and the notes up to their
release fade, bit for bit. A plan ends with its last sound, the app's
melody with its last note, so after a detached last note the app's mix
is longer by silence.

A melody on the organ mixed by the formula is level 1's `Run` of the
same notes, each step on its key, bit for bit (legato and detached,
repeats, rests, keys past the compass, A4 = 415 Hz, a twelve-offset
table, a note held to the 20 s render), up to where the plan ends with
its last sound, but:

- the run holds a loud mix to its peak limit (−1 dBFS), the plan leaves
  that to the caller: a mix peaking above it differs;
- `Variation::PerSound` gives each sound its own seed, which a `Run`,
  drawing all its notes from one seed, does not match: only
  `Variation::Same` does.

A melody on the flute or the clarinet mixed by the formula is level 1's
`Run` of the same notes, bit for bit, but:

- on the flute, where a note of its own attack sounds to within 80 ms
  of the length the run renders it for (1.6 s, a longer one in whole
  seconds), and below 65 Hz: the planner renders the flute for a note's
  length (see "Longer renders of an id");
- where a slurred note goes on: the run reads it from a zero crossing,
  the plan from its entry, up to a period earlier.

The peak limit of the first deviation above holds here too.

Known limits of this version:

- `Join::Slur` stays `Unsupported` in a melody (the owner's decision); a
  melody slurs where `Join::Auto` chooses to.
- Notes of a melody that overlap or start together are an
  `InvalidEvent`: chords and voices are `Style::Harmony`'s.
- An organ melody ignores the events' weights: its accents are the
  lean of downbeats and `OrganTouch::Articulated`, which chiff does not
  have.
- `Track::sections` do not change a melody: the organ's unit of value
  is that of the whole melody, the app's that of each section of a
  metre.
- The organ's song parts with chords (shared notes held, glides) wait
  for `Style::Harmony`.
- `Track::time_scale` scales a part's gaps by multiplying, the app by
  dividing by its `tempoFactor` (1 / `time_scale`): where the two
  round to the µs on either side of a half, they are 1 µs apart.
- A part on the plain tone, the piano, the harp, the harpsichord, the
  guitar and the organ is `Unsupported` (`Capability::Part`), as are
  chords in a part (`Style::Harmony`).
- Whether a tongued note's start goes on is decided for its pitch,
  attack and seed together, by the longest of their notes, as the runs
  do; a note of them that ends before the crossfade has no placement of
  the clip of its own attack.
- The 19.92 s cap is tested on what a note reads from its clip, not on
  how long it is held: a slurred flute note held about 19.9 s may be
  capped, and so skip its slur's fade-out.

Later steps: `Style::Harmony`; level 1's `Run` rendered through a plan
and the formula, a step of its own.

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
- The app renders the plain tone and the clarinet for 1.5 s whatever
  a note's length; the planner renders them for their length, so their
  notes differ from the app's throughout. The table above shows how
  much against 20 s renders, a stand-in for the app's 1.5 s ones: the
  clarinet up to −8 dBFS at 200 ms, the plain tone up to −41 dBFS at
  0.5 s.
