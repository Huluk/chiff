# Organ: how it works

- **Use it:** [organ](../../instruments/organ.md)
- **Code:** `crates/chiff/src/instrument/organ/`, on the additive tone of `synth/`
- **Recipes:** of the [flue stops](../../../tuning/flues/README.md), of the [Krummhorn](../../../tuning/reeds/README.md), and of the [swell box](../../../tuning/swell/README.md); what the rest is fitted to is [below](#fitted-to)

## Compass

The written keys F1 to C7 (MIDI 29 to 96,
`Organ::COMPASS`), a note's key the one it is played on
([keys](../../instruments/organ.md#keys)), else the nearest MIDI note to its pitch on the
A4 = 440 Hz scale: a pitch from key 28.5 up to, not including, key
96.5, about 42.41 Hz to below 2 154.33 Hz (at the two edges, the
rounding of the key decides). A pitch below plays at its own pitch
with F1's data, one above with C7's. The ranks break back: the
Superoctave an octave from C♯5, the Mixture's ranks from C6, C5, G5
and G4; the Quint never does. A rank whose first partial lies at or
above half the sample rate drops out while the others sound; a pitch
at which every drawn rank would (or below 1 Hz) is
[`InvalidPitch`](../../errors.md#errors-of-a-sound): from the whole rate with
the Bourdon drawn, from half of it with an 8′ stop, else from about a quarter with the
Octave, the Flute or a
broken-back Superoctave as the lowest rank, a sixth with the Quint or
the Mixture.
The flue stops' voices are measured from the key C2 (MIDI 36); below it, F1
to B1 sound with C2's partials (the Bourdon's F1 is F0, 21.8 Hz). The Trumpet's and the Oboe's have
harmonic rows from F1 (MIDI 29), the rows of 29 to 31 (Trumpet) and
29 to 34 (Oboe) equal. A partial at or above half the sample rate is
left out.

## Keys

A note may name the key it is played on, `key`: the
written key pressed, a MIDI note number (`Note::key`;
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
before; so is each note of a `Sound::Chord`, which takes no keys (a
track's chord is played on its written ones). In a melody, notes of one pitch and key are one pitch: rendered
once, a repeat of it stops before it.

## Order of the stops

The Bourdon, the Flute and the Krummhorn stand last in `OrganStop::ALL`, though not in the length of
their pipes: a stop's place there gives its bit in clip ids and the seeds of its ranks, so
the older stops kept theirs and sound as before. The first rank of the longest footage
sounds the pitch exactly, the others 1 to 2 cents off: with the Bourdon drawn, that is
the Bourdon. A tone's partials lie on whole multiples of its pitch, so with the Bourdon the
tone is made an octave down and every rank's ratio doubled.

## Melodies

Each note is held as the touch
has it: legato into the next note of another pitch, sounding on 80 ms
past where it starts, as a pipe speaks on after its key; before a rest
a legato note is held for its length, and so is the last; detached for
0.8 of its length wherever it stands, at most as long as legato. A note
sounds at most 60 s, so a legato note of the longest length is not held
on into the next. A note held into the next fades out over its last
80 ms, any other over 80 ms after where it stops, at most up to the next. A repeated pitch stops before the repeat by half the length of
the note before, at most the melody's unit of value (its most common note
length, within 1 ms) and 1 s, the note sounding at least 50 ms (Dupré).
`OrganTouch::Articulated` holds weak beats detached, by the notes'
weights. More on tracks of the organ: [the planner](../planner.md).

## Flue pipes that live

A flue pipe held is never still (`pipes.rs`, values by note from
[the recipe](../../../tuning/flues/README.md)):

- each partial drifts in level on a course of its own, the first by 0.1 to 0.5 dB, soft and
  high ones by up to 4 dB;
- the pipe's wind sounds along, noise from 0.6 to 8 times its pitch. All ranks of a note
  share one noise, up to 8 times their mean pitch, to save time;
- each key has harmonics of its own, half way between its recorded pipe and the pipes
  around it. They are fixed: a key sounds alike each time but for its drift and wind.

This costs about a tenth more time for a plenum, up to 60 % for a single stop.

## Swell box

`organ/swell.rs`: the finished note, already at note loudness, goes through one
second-order high shelf and a gain, so a closed box really is quieter. What a closed box takes
is in the data (`SwellBox`, in `chiff-organ`), fitted by
[its recipe](../../../tuning/swell/README.md). Part open it takes its share of every dB: even
steps of the pedal are even steps in loudness. That is chosen, not measured, as the
recordings do not tell how far the shutters stood open while they moved.

Open, the filter is skipped and every sample is as it was before there was a box; the
ids of clips too.

Each note and chord has its own opening (`Note::swell`), as a guitar's has its palm. It is
part of what makes two notes one clip. A `Sound::Chord` goes through the box after it is set
to note loudness, which would otherwise give back what the box takes.

The box does not move within a sound. So a held chord has no crescendo, and a key shared by
two chords is struck again where the second opens the box otherwise. A pedal that moves over a
track would have to act on the track's sum, or on each clip from where it starts.

`Timeline::estimate` takes off what the box takes at 1.5 times a note's pitch. Against the
rendered loudness that is within 3 dB for the flue stops and 4 dB for a low reed.

## Seed

The seed varies what changes from one key press to the next: how each
partial of a flue pipe drifts, a reed's waver in level (±2.5 %, about 5 Hz),
the noise of the flue pipes' wind and chiff and the reeds' noise and flicker. Each pipe's detune (1 to
2 cents, a unison 0.25 to 0.5 cents off its partner) and start phase stay
fixed by key and rank.

## Fitted to

The stops are measured on the Piteå School of Music organ sample set
(CC BY-SA 2.5 SE). The Gedackt 8′ is pooled from two stops of it and two
of the Versilian Community Sample Library (CC0). The Principal, the Octave 4′, the
Quint, the Superoctave, the Bourdon 16′ and the Flute 4′ (a Koppelflöte) have voices of
their own, as has the Gedackt, fitted by
[their recipe](../../../tuning/flues/README.md); the Mixture is voiced as the
Principal 8′. The Krummhorn 8′ (Piteå's Cromorne) is fitted by
[its recipe](../../../tuning/reeds/README.md). The Trumpet, the Oboe, their levels against the
Principal and the chiff's puff come from Tontreffer, without a recipe. The
levels of the Principal, the Gedackt and the Mixture were set by ear; the others' are in the
recipes' inputs. The Octave's, the Quint's and the Superoctave's change along the keys, read at the pitch
of the pipe: where the Superoctave breaks back it is as loud as the pipe that sounds. The
measured values live in `chiff-organ` alone, which says what using
them asks of a caller (`OrganStops::credits`,
[its credits](../../../crates/chiff-organ/CREDITS.md)); `chiff` holds the
model and the stops' layout, ours and MIT.
