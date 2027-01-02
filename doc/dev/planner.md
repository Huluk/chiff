# The planner

How a [track](../tracks.md) becomes sounds and places for them. Nothing here is part
of the interface: callers give a track to `Part::track` and hear the result.
The code is `crates/chiff/src/plan/`.

A plan lists the level-1 sounds a track needs, its *clips*, each rendered once and
placed many times, and where each one sounds, its *placements*. A harp playing C4,
D4 and C4 again, each 400 ms, has four clips, C4 and D4 held and the release of
each, and six placements, a held note and its release for each of the three.
[The timeline](../timeline.md) renders the clips on demand and mixes them.

What a caller has to know of the styles is in [tracks](../tracks.md#styles). Beyond
that:

- A key's Hz is found inside planning only, the same in every track of a session.
- A note alone on the flute or the clarinet is planned as a melody of that note, so
  under `Join::Auto` it starts as a phrase does: tongued where it is short against
  the instrument's attack ([tonguing](../articulation.md#tonguing-under-auto)), or a
  tap of 150 ms would end before the flute has spoken.
  `Join::Onset(Onset::Natural)` keeps the instrument's own attack. A tongued onset
  is level 1's `Onset::Tongued`, its attack fraction in its clip's id.
- A chord alone is one clip where the instrument has chords. On the plain tone, the
  flute and the clarinet it is notes struck together, or at the offsets of
  `Spread::Offsets`, each held to the chord's end; an accent's boost is on every note
  of the accented pitch.
- Each hit is a clip of its own strength; only the track's fade-out cuts one short.
- A chord event in a harmony is its notes one by one, each with its own seed. On the harp
  a seed other than 0 also plucks its strings a little late and louder or softer
  ([Rolls](instruments/harp.md#chords-placed-note-by-note)).
- `Track::tempo_factor` is Tontreffer's `tempoFactor`: a harmony's chord window and
  gaps, in written time, are divided by it and rounded to the µs as the app does.
  Other styles ignore it, as they do `TrackNote::hand`.

In which order a track is checked is in [order of checks](checks.md#a-track).

## Clips and ids

A clip is a level-1 note, chord or hit, a voice's legato line, or a
passage of a cello's melody, at its
level-1 loudness. Its `ClipId`
holds what its samples depend on, its length aside: the id's format
(`k1`), the instrument and its options (the guitar's kind and
attack, `piano_pedal` for the piano with its pedal down (`piano_upright` and
`piano_upright_pedal` for the upright; `piano_pedal50` halfway), `harp_folk` for the folk harp, the
flute's kind
and the bits of its vibrato), the model's
`revision`, the sample rate, the kind of sound, the bits of each Hz, a
chord's accent, direction and spread, the bits of an emphasis other than
0 (`-e`, of a chord's notes apart by `_`), the palm on a guitar's strings
(`-palm50`), how far the organ's swell box is open where not wide (`-swell25`), a hit's strength (`hit`, `hit-acc`), and the seed where the model uses one (not on the plain tone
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
line with the note's Hz and phone. A passage of the cello's holds its steps, one more on
either side where there is one, and how each of its bows is led; a note alone holds its
length, as its bow is shaped by it. A guitar's and a cello's hold how their open strings
are tuned where A4 is not 440 Hz, in semitones from there as bits
(`guitar_flat_top_strung…`). A4 is where the table puts key 69 if twelve of its keys are
an octave, else the session's. A piano's with the pedal down holds a hash of the pitches
of all keys (`KeyTuning`, to 1/1000 cent) where they are not in equal temperament at A4 =
440 Hz (`piano_pedal_strung…`).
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
is still rendered whole and cut there. The cello is rendered for its note and its
release of 600 ms, over which it rings out by itself.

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
| Voice, cello | not applicable: the id holds the length |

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
- A stroke is let go at the end of its length or by the next stroke, on the guitar
  [string by string](#strums); with
  `NoteEnd::Fade` it fades out over its last 40 ms, right into the next.
- A chord of no pitches is checked as level 1 checks a chord (offsets
  on it are an `InvalidSpread`) and is silence: no clip, no
  placement.
- Strokes of the harp that overlap add.
- A melody on the flute and the clarinet is joined by `synth/run.rs`: a gap between notes is a rest;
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
- A melody on the organ follows `organ::run::plan`: a gap between notes is a rest; with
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
  key and seed is one clip, rendered as long as its longest note sounds; each note held into the next is cut there and
  faded out over its last 80 ms.
- A melody on the voice is sung in [lines](../instruments/voice.md#lines): each legato line, up to a rest
  or a note started anew, is one clip, placed whole,
  sung from its first note's seed; a line sung again is the same clip. A
  note of another gain than the one before is reached in the same 80 ms as
  its pitch, one that repeats the pitch after a dip. Weights are not read, as in the app, whose sung melodies have
  no accents. A line over 60 s (`MAX_RUN`) is an `InvalidLength` at
  its first note. A voice's note alone is level 1's note. Among others the
  room of a note or a line rings 50 ms past its release. A line that sounds no
  sample has no placement.
- A melody on the cello is bowed in `instrument/cello/passage.rs` and `plan/bowed.rs`, and phrased as a whole. It is rendered
  in passages, each a clip from the start of a phrase on, about 6 s, so that a long
  melody sounds before all of it is rendered and may last longer than 60 s. Each knows
  the note before it and the one after, so its first bow starts and its last ends as in
  one passage, and the string and the wood ring on under the next. Only how far in its swing
  the string is does not pass over. Two notes of one pitch on one string would then leave
  a hole, so there a passage goes on, for 30 s at most. A note of another gain than
  the one before is reached over 35 ms, as long as the string swings on where the bow
  turns. Slurs are cut to bows of 2 s (`LONGEST_BOW`), or a quick tune would lie on a
  single bow.
- A harmony on the bowed cello is played as a melody is, in passages, with what each string does
  on each note of its line (`plan/together.rs`,
  [how](instruments/cello.md#two-strings)). Its chords are told apart as below, in
  written time, but that notes which do not sound together are none, however quick. A note
  that lasts up to 100 ms of written time into the next, and no longer than half of either,
  ends there. Hands are not told apart.
- Any other harmony is Tontreffer's `TrackRequest`, rule for rule, its times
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
  [a MIDI file](../../crates/chiff-midi/README.md) recorded from a player; the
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
  else 50 ms before it, on a harpsichord, a piano or a guitar let go 20 ms, where the repeat is over twice that after the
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
  it or after a rest, it stops 50 ms early (a harpsichord, a piano or a guitar let go 20 ms), or a quarter of the time
  between the two starts where that is at most twice as long, but on the harp,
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
  most 30 ms, on the harpsichord 60. On the harpsichord a note from 0.5 to below 1 stops at its
  end at the latest (no ring into the next; the organ's rings on); below
  0.5, on the organ only where articulated, it is held 82 % of its
  length (from 0.3), 65 % (from 0.15) or 58 %, at least 50 ms, never
  longer than it would be. A melody can hold no rest after its last
  note: one note alone at 0 starts on time, where the app delays it
  before a rest. A note without a weight is not accented, as the app's
  melodies without weights: at its gain, and on the harpsichord and the
  organ on time and held as written. Weight 0 is −2 dB, and held 58 % on
  the harpsichord and the articulated organ, as in the app. Neither is
  ever accented by loudness in the app; here the harpsichord is, by half as many dB as the
  others. Both are the owner's choice (2027-01-02): its hardest touch is some 3 dB stronger than
  its gentlest (MacRitchie and Nuti 2015, on a harpsichord of 1788), and an accent is
  heard from a gap longer by 5 to 10 % of the beat (Povel and Okkerman 1981; read in
  abstract only), 60 ms at 100 beats a minute. No measurement of how late harpsichordists
  play a downbeat was found. In a harmony the harpsichord's rules are the
  same, but what starts together in both hands (the chords above, over both) is
  late together, by a sixth of its shortest note at its strongest weight, so
  that a chord stays one; each note is held short by its own weight and
  length. This is chiff's own; the app plays such a harmony as written. The
  organ starts no downbeat of a harmony late.
- `Variation::Same` gives every sound the track's seed;
  `Variation::PerSound` a seed from the track's seed, the sound's start
  and its pitches (SplitMix64), so a note inserted elsewhere changes no
  other. The plain tone ignores the seed: its sounds alike stay one clip.


## Note ends

What `Track::note_end` means is in [tracks](../tracks.md#how-notes-end). How a
release sounds is the instrument's:

| Instrument | After the end |
|---|---|
| [Piano](../instruments/piano.md#release), [harp](../instruments/harp.md#release), [harpsichord](../instruments/harpsichord.md#release), [guitar](../instruments/guitar.md#note-ends) | a release of its own, a second placement |
| Organ, flute | the note's placement goes on, fading out over 80 ms (the flute's breath with its tone) |
| Clarinet | likewise, over 60 ms |
| Plain tone | likewise, over 20 ms |
| Voice | in its clip, over 100 ms for a note alone, [200 ms for a line](instruments/voice.md#lines) |
| Cello | in its clip in a melody, the string and the wood ringing on for 600 ms |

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
- A new stroke on a key ends the sound of that key before it. A repeat
  of a pitch cuts the note before it by the rules above, also in a harmony
  without a lead, where with `NoteEnd::Fade` it sounds on. The release fades
  out over 10 ms to where the stroke starts. A note let go less than 10 ms
  before that stroke keeps its plain fade, without a release, ending where the
  stroke starts at the latest. The release of a harpsichord, a guitar or a piano is not
  cut there: its strings are damped already, and a stroke speaks some ms after its
  start (a harpsichord's 12), so a fade up to there left a hole. A piano's fades out
  over the first 80 ms of the new stroke, as the hammer takes the string over: the
  keys above D♯6, which have no damper, otherwise pile up in quick repeats, up to
  7 dB at F♯6. A string of the harp is not cut: let go at most
  50 ms before it is plucked again it rings on to there, where the finger
  stops it, and what is left of its swing sounds on under the new pluck. That
  is by ear: in the recordings of HARPSET a string repeated after 0.3 to 0.4 s
  is mostly stopped some 0.1 s before, and the sound falls by about 20 dB,
  though never to silence. A strum (`Style::Strums`) on the guitar stops
  the strings it strikes ([strums](#strums)).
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

## Strums

On the guitar a stroke stops only the strings it strikes; the others ring on to the end of
their own stroke. The written length therefore says when the left hand leaves the chord, and
the planner does not guess it from the pitches.

- Which string a note is on is what the model takes it for (`strings_of`): from the highest
  note down, each where it lies lowest on the neck. The upper notes of a grip alone come out on
  the strings they have in the grip. A note of the very same pitch stops the one before even
  where the two come out on different strings.
- A string stops where the stroke that strikes it begins to sound, all struck strings at once,
  not each as the hand reaches it.
- A stroke whose strings stop together is one clip, as it always was, with the id it always had.
  Otherwise it is a clip for each group of strings that stop together, `-only` and the strings
  as bits in its id. Each starts with the stroke and is rendered at the level of the whole
  stroke, so that the parts add up to it (within 2e-6 in
  `strings_apart_add_up_to_the_strum`).
- A string that ends with no stroke following is let go with a release of its own, which the
  next stroke ends. The hand on it is as loud as the strings it stops.
- The estimate of loudness takes the strings of a stroke to be equally loud.

Cutting by the pitch alone was not enough: another chord on the same string would have sounded
together with the one before. The harp's strokes are whole, and add where they overlap.

## Slurs asked for in a melody

A melody of the flute, the clarinet, the cello or the voice takes `Join::Slur`
(`melody::reach_slurs`). It was `Unsupported` up to 0.2, where only the public runs of level 1
slurred on request; tracks took their place ([why](design.md#two-levels)).

- The note before ends at most 15 ms sooner (`TOUCHING`, as on the guitar) and is held up to
  the slur. An overlap is an `InvalidEvent`, as anywhere in a melody.
- On the cello it stays on the bow, however long that gets. Where the bow is to turn after
  2 s, it turns on a note slurred only for being short, never on this one.
- An ornament may bring the pitch before right before the slurred note, as one that leans on
  it from below does. That note then starts anew (`melody::part_ornaments`), on the guitar too.

## Slurs on the guitar

`plan/slurred.rs`. A note with `Join::Slur` is slurred to one of another pitch and the same
hand that ends within 15 ms of its start, the nearest in pitch; no two are slurred to one.
The notes of a string so linked are planned as the others are (a repeat stops one sooner, a
fade-out ends it), then gathered into one clip and one placement:

- The clip is a `Legato` (`plan/legato.rs`) with the emphasis of each note, at the level the
  first note has alone. Its steps last from start to start, so a gap or an overlap
  between two notes is not heard. It holds its release, 400 ms; with
  `NoteEnd::Fade` the placement cuts it.
- A note of another gain or weight than the one before is reached by a glide of 3 ms, as
  the string passes on to its pitch: as late after the note's start as the pluck is heard
  after its own. Begun at the note's start and over 10 ms, it raised the pitch before by up
  to 8 dB first, and a trill stumbled.
- It is plucked [in step](#in-step) as its first note, which counts as ringing up to
  its first slur.
- Its string is that of its lowest note, whatever else sounds: the other notes do not
  stop for it, as none do outside of `fingerstyle`.

## The pedal

A note let go while `Track::pedal` is down is held to where it comes up, at most to
the next stroke of its key and to the end of the track's fade-out. It ends there as
any note, by `Track::note_end`. A note that sounds with the pedal down for at least
half its time is played with `PianoPedal::DOWN`, a clip of its own; the others as
they are. Let go where the pedal is partly down (between a quarter and three quarters),
also where it has just come up to there from further down, a note is played with that
depth instead, and its release, up to 2 s long, fades out over 80 ms from where the pedal
is lifted by half of it or more (a guess). The other way a release is not damped less again.
The marks are sorted by time, those of one time left in the order given, so the
pedal can come up and go down again at one sample. Left down, it comes up at the sample at
which the last key is let go: without an end its notes would ring for up to a minute, and
a repeat of the piece would wait for them (`Part::held`).

## The organ

The planner plays the organ alone (`Style::Single`) and in melodies
(`Style::Melody`), each note on its written key: `Pitch::Key(k)`, and
`Pitch::Exact`'s key whatever its cents, as `Note::key` (see
[keys](../instruments/organ.md#keys)); its Hz is the session's. A note alone is rendered as long
as it sounds and faded out over 80 ms after its length; a chord alone likewise, as
one clip. In a melody each pitch, key and seed is one clip, each note faded out over 80 ms, up to where it stops
if held into the next, else after it. A downbeat (a note of weight 1) starts up to 30 ms late, weak
beats are held short with `OrganTouch::Articulated`, and
`Track::sections` count the unit of value anew, as where the metre
changes. A clip's id holds the key. A
note is refused only where every drawn rank would be silent, as level 1
refuses it (`InvalidPitch` at its event).

## The voice

One singer a track, each legato line one clip. In a melody a hum by a voice that sings a vowel, or
the other way round, is `Unsupported` (`Capability::Phone`), as is any phone on
another instrument.

## When the notes are heard

Every note is placed where it is heard on its written start: `rules::Heard` asks the
renderer for the attack point of each sound (once for each note but its length, where that
does not matter) and the placement starts that much sooner, its `ahead`. Before the clips
are placed all starts are moved on by `rules::LEAD`, 1 s, so that none is below 0; the
plan's `lead_in` is how far the first placement lies before the written 0.

- The rules that join notes (gaps, chords that count as one, slurs, sections, the unit of
  value) go by written times. Only what is placed moves.
- A placement read from a held level is a slur of the flute or the clarinet. Its crossfade
  crosses at the written start, so it is not moved.
- A note ends where the next begins to sound, not where that is written.
- A cello's passage and a voice's line move their own notes: the cello's bow
  takes up to half the rest before, and then up to half the note before; a voice's glide
  passes its middle at the written start.
- A rolled chord moves by the attack point of the note `OnBeat` names. Offsets the caller
  gave move by the attack point of the note at offset 0 alone.
- A guitar's note, not a strum, is then moved by up to 2 ms ([in step](#in-step)).
- A strum stops where the next one begins to sound, but keeps at least half its time; on the
  guitar only with `NoteEnd::Fade`, and only where it is written to end by then.
- Notes of no length are not moved, as they would become audible.
- The limiter's cells and the mixers count from the first sample, lead-in included.

The fixtures of Tontreffer's rules hold placements at the written starts. Their tests plan
with `Session::__heard_at_once`, which takes every attack point as 0.

A list of the times notes are heard was built first and dropped: with the notes in place it
would only repeat the written starts.

### In step

`plan/in_step.rs`. A guitar's strings are in tune to a fraction of a Hz and their low
partials all start in the same phase, whatever the seed. So where the pitch of one note is
a partial of another that rings, as C4 over C3 or E4 over A2, the two stay as they met: in
step, or against each other. Which of them hung on the ms at which the later was plucked,
and so on the tempo, the rubato and the unevenness.

- **Rule**: notes are taken by their start. Each is moved by the least that brings it to 95 %
  of the best step within 2 ms either way, weighed by how loud the partials that meet are.
- **Compared** 0.1 s after the pluck, as the model has the partials then, without
  rendering. Only a pitch within 1 Hz of one of the other's lowest six partials
  counts. A string damped by then, or plucked again on the same key, does not:
  it counts as let go.
- **A string just let go** meets the next note too, for up to 50 ms, if their pitches lie
  within 50 Hz, on the same key too: it is compared 4 ms after the note is heard to start, by its last pitch if
  notes were slurred on it, and counts the less the longer it has been let go. Cancelled
  there, a note is heard 10 to 15 ms late, and a trill before it stumbles. Of 1760 pairs of
  notes 1, 2 or 4 semitones apart (nylon and steel, plucked and slurred) 41 lost more than
  3 dB of their first 14 ms, the worst 6.8 dB; now none does, the worst 1.6 dB.
  A note struck again on the same key was left out at first: the nylon guitar's G sharp above middle C,
  which rings on long, lost 1.5 to 5 dB in 16 of 5975 notes of 91 tunes
  ([chiff-check](../../crates/chiff-check/README.md#does-a-tune-come-out-even)); now the worst of all is 0.7 dB.
- **2 ms** is half a period of 250 Hz. Below that a note may stay up to 0.55 ms (G3) short of in step.
- **Clips** stay as they are: only placements move.
- **What it changes**: Ode to Joy in three keys, played fingerstyle at two tempi with
  different rubato, unevenness and seeds, 1440 notes of the tune. 44 lost more than 3 dB of
  their fundamental to the accompaniment, the worst 14 dB; now none does, the worst 1.8 dB.
- **Not on the harp**: none of the same 1440 notes lost more than 3 dB there. The partials
  of its recorded strings lie further apart, so they beat instead of cancelling.
- **Moving them only a quarter turn**, so that they no longer cancel, was tried by ear and
  was not enough: a note plucked with its bass is in step with it, and the same note after
  it was still too soft.

## The timeline's sum

Each track is mixed apart by [its formula](#placements-and-the-mix),
its fade included, then added; each part is multiplied by its gain and added in
the order the parts were added, each sum rounded to f32.

Where the sum goes above 0.89 (−1 dBFS) it is held there by Tontreffer's
`LevelRule`. The sum is cut into cells of 1 ms; a cell over the limit
pulls the gain down to what it needs, over itself and the cell before,
reached over 5 cells and left over 200; where pulls overlap, the deepest
wins. Everywhere else the samples are the sum's, bit for bit.
`Timeline::unlimited` gives the plain sum, which may go above full scale. After a
`seek`, the first `fill` also mixes the 0.2 s before it, which the gain depends on.
In stereo one gain holds both sides, so that nothing moves when it sets in.

### Stereo

The defaults of `Stereo`, 8 dB and 0.4 ms, are worked out for a pair of microphones as
concerts are recorded with (ORTF: two cardioids 17 cm apart, 110° between them) and a
source at the edge of what it covers, 48° off the middle. There is no filter for the
shadow of the head: over speakers the listener's own head makes it. Added into one
again, a part wholly to a side comes out 4 dB weaker around 1.25 kHz and its odd
multiples and 3 dB stronger between them.

### The loudness estimate

`Timeline::estimate` adds the notes that sound at one moment by power, but the same
sound started twice at once by phase. It takes 0.1 ms, and finished audio is measured
for it. Against `Timeline::measure`, on 24 songs with every pitched instrument:

| Estimate of | Off by (dB) |
|---|---|
| all tracks | −1.7 to 0.9 |
| two tracks playing one line on one instrument | −0.6 to 0.8 |
| a single track, a line | −0.3 to 1.7 |
| a single track, chords and two hands | −2.4 to 1.0 |

With pieces at −16 LUFS the limiter lowers fewer than 1 % of them, by 0.2 dB at most; at
−14 LUFS 15 %, by up to 2.2 dB.

## Fixtures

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

Known limits of this version:

- Notes of a melody that overlap or start together are an
  `InvalidEvent`: chords and voices are `Style::Harmony`'s.
- In a harmony, `Join::Slur` is `Unsupported` but on the guitar; `Join::Onset` on the
  flute and the clarinet sets a note's attack, and such a note is never
  slurred into. Notes of one pitch and start merged into one keep the
  first one's gain and seed.
- Whether a tongued note's start goes on is decided for its pitch,
  attack and seed together, by the longest of their
  notes; a note of them that ends before the crossfade has no placement of
  the clip of its own attack.
- The 59.92 s cap is tested on what a note reads from its clip, not on
  how long it is held: a slurred flute note held about 59.9 s may be
  capped, and so skip its slur's fade-out.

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
