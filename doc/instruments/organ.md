# Organ

`Instrument::Organ`: a pipe organ of eight stops, each note the ranks of
the drawn stops in one additive tone, at note loudness. Model:
`crates/chiff/src/instrument/organ/`, on the additive tone of `synth/`.
Its stops are measured data: the voices of the pipes and the levels of
the ranks come from the optional package
[`chiff-organ`](../../crates/chiff-organ/README.md) (data CC BY-SA 4.0),
handed to the renderer through `Data`
([measured data](../concepts.md#measured-data)). Without it there is no
organ: every organ sound is [`MissingData`](../errors.md#missingdata),
checked before the rest of the sound; with the stops given, a hit,
which the organ does not play, is
[`Unsupported`](../errors.md#unsupported) once its registration
passes.

- **Plays**: notes, [chords](../articulation.md#chords), their keys
  struck together, and runs; in the planner, `Style::Single`,
  `Style::Melody` and `Style::Harmony` ([planner](#planner)).
  No tongued onsets, no slurs.
- **Options**: `registration`, the stops drawn (`Registration::LIGHT` by
  default); `touch`, how a run joins its notes (`OrganTouch::Legato` by
  default).
- **Stops**: Gedackt 8′, Principal 8′, Octave 4′, Quint 2⅔′,
  Superoctave 2′, Mixture IV, Trumpet 8′ and Oboe 8′ (`OrganStop::ALL`,
  with `footage()` and `is_reed()`). Any set of them but none plays:
  a 4′ alone sounds an octave up; an empty registration is
  [`InvalidRegistration`](../errors.md#invalidregistration). Six presets:
  `SOFT` (the Gedackt), `LIGHT` (Principal 8′ and Octave 4′), `BRIGHT`
  (with the Quint and the Superoctave), `PLENUM` (with the Mixture),
  `TRUMPET`, `OBOE`; the rank levels are set against them.
- **Compass**: the written keys F1 to C7 (MIDI 29 to 96,
  `Organ::COMPASS`), a note's key the one it is played on
  ([keys](#keys)), else the nearest MIDI note to its pitch on the
  A4 = 440 Hz scale: a pitch from key 28.5 up to, not including, key
  96.5, about 42.41 Hz to below 2 154.33 Hz (at the two edges, the
  rounding of the key decides). A pitch below plays at its own pitch
  with F1's data, one above with C7's. The ranks break back: the
  Superoctave an octave from C♯5, the Mixture's ranks from C6, C5, G5
  and G4; the Quint never does. A rank whose first partial lies at or
  above half the sample rate drops out while the others sound; a pitch
  at which every drawn rank would (or below 1 Hz) is
  [`InvalidPitch`](../errors.md#invalidpitch): from half the rate with
  an 8′ stop drawn, else from about a quarter of it with the Octave or a
  broken-back Superoctave as the lowest rank, a sixth with the Quint or
  the Mixture.
  The flue stops' voices are measured from C2 (MIDI 36); below it, F1
  to B1 sound with C2's partials. The Trumpet's and the Oboe's have
  harmonic rows from F1 (MIDI 29), the rows of 29 to 31 (Trumpet) and
  29 to 34 (Oboe) equal. A partial at or above half the sample rate is
  left out.
- **Length**: a note is held for its length, then its pipes close over
  80 ms
  ([a note's length](../concepts.md#a-notes-length)).

## Keys

A note or a run's step may name the key it is played on, `key`: the
written key pressed, a MIDI note number (`Note::key`, `Step::key`;
`"key"` in JSON). **Unstable**: what it changes may change in any
release until Tontreffer sends it. The key decides what the organ
builder chose by key: the compass's edges (a key below F1 plays with
F1's data, above C7 with C7's), the break-back of the ranks (the
Superoctave from key 73, C♯5, whatever its pitch) and the reeds'
levels, read at the key. Everything else follows the pipe's own pitch:
the pitches of the ranks, their speech, harmonics, flicker and noise,
the chiff, and the seeds. So at A4 = 415 Hz, the key C♯5 breaks the
Superoctave back at about 523 Hz, where a note without a key, read as
the key nearest at 440 (C5), does not. The key and the pitch are not
checked against each other. In a Scala tuning the key is the key
number, whatever pitch it is tuned to. Without a key, a note is read at
the key nearest its pitch at A4 = 440 Hz, fractions included, as
before; so is each note of a level-1 `Chord`, which takes no keys (a
track's chord is played on its written ones). In a run, notes of one pitch and key are one pitch: rendered
once, a repeat of it stops before it.

## Runs

A run is as long as its steps together. Each note is held as the touch
has it: legato into the next note of another pitch, sounding on 80 ms
past where it starts, as a pipe speaks on after its key; before a rest
a legato note is held for its length, and so is the last; detached for
0.8 of its length wherever it stands, at most as long as legato. A note
sounds at most 60 s, so a legato note of the longest length is not held
on into the next. A note held into the next fades out over its last
80 ms, any other over 80 ms after where it stops, at most up to the next. A repeated pitch stops before the repeat by half the length of
the note before, at most the run's unit of value (its most common note
length, within 1 ms) and 1 s, the note sounding at least 50 ms (Dupré).
Where notes overlap, the peak is held to −1 dBFS. `OrganTouch::Articulated`
(weak beats detached) is for the planner's melodies and harmonies, whose
notes have weights; a run of it is `Unsupported`.

## Planner

The planner plays the organ alone (`Style::Single`) and in melodies
(`Style::Melody`), each note on its written key: `Pitch::Key(k)`, and
`Pitch::Exact`'s key whatever its cents, as `Note::key` (see
[keys](#keys)); its Hz is the session's. A note alone is rendered as
Tontreffer renders an organ note, 1.5 s, a longer one in whole seconds,
and faded out over 80 ms after its length; a chord alone likewise, as
one clip. A melody follows the rules
of the runs, the same code: each pitch, key and seed one clip, rendered
as the runs render it, each note faded out over 80 ms, up to where it stops
if held into the next, else after it. A downbeat (a note of weight 1) starts up to 30 ms late, weak
beats are held short with `OrganTouch::Articulated`, and
`Track::sections` count the unit of value anew, as where the metre
changes. Without weights and sections, a melody mixed by the formula is
the run's bit for bit, but a plan does not hold the peak to −1 dBFS as a
run does (a mix peaking above that differs), and `Variation::PerSound`
is not matched by a run of one seed. Every sample of an organ note
depends on the length rendered, so its clip id holds the length, and the key. A
note is refused only where every drawn rank would be silent, as level 1
refuses it (`InvalidPitch` at its event). See
[the planner](../planner.md).

## Seed

The seed varies what changes from one key press to the next: each
rank's waver in level (±2.5 %, about 5 Hz), the noise of the flue
pipes' chiff and the reeds' noise and flicker. Each pipe's detune (1 to
2 cents, a unison 0.25 to 0.5 cents off its partner) and start phase stay
fixed by key and rank. A run draws all its notes from its seed.

## Fitted to

The Principal 8′ (and the ranks voiced as it), the Trumpet 8′ and the
Oboe 8′, the reeds' levels against the Principal and the chiff's puff
are measured on the Piteå School of Music organ sample set (CC BY-SA 2.5
SE); the Gedackt 8′ is pooled from the Versilian Community Sample
Library (CC0) and the Silbermann and Cuntz positives of the
Musikinstrumentenmuseum der Universität Leipzig (CC BY-SA 4.0). The
measured values live in `chiff-organ` alone, which says what using
them asks of a caller (`OrganStops::credits`,
[its credits](../../crates/chiff-organ/CREDITS.md)); `chiff` holds the
model and the stops' layout, ours and MIT.
