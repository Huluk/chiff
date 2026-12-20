# Flute

`Instrument::Flute`: a flute blown without vibrato, its breath heard
with it, at note loudness: the bass, alto and concert flute and the
piccolo, blended by pitch or one alone. Model:
`crates/chiff/src/instrument/flute/`, on the additive tone of `synth/`.

- **Plays**: notes and runs, tongued or slurred
  ([articulation](../articulation.md#steps-of-a-run)). No chords.
- **Options**: `sound`: `FluteSound::Blend`, the default, blends the
  kinds of flute by pitch as fitted; `FluteSound::Only(kind)` plays every
  note by one kind, whatever its pitch.
- **Kinds**: bass, alto, concert and piccolo. `FluteKind::range` gives
  each kind's range as fitted, as MIDI note numbers (60 is C4, 69 is
  A4 = 440 Hz): bass C3–B4, alto G3–B4, concert B3–B6, piccolo D5–A♯7;
  for a caller choosing a kind per note.
- **Tonguing**: under `Join::Auto`, 0.3 or 0.45 of its own attack time
  after a close note, 0.3, 0.55 or the whole at a phrase's start
  ([tonguing](../articulation.md#tonguing-under-auto)). A tongued note
  alone takes `attack_fraction` of its own attack time.
- **Length**: the tone of a note ends at the length, faded over 80 ms
  within it; its breath fades from there to 70 ms past the length, so
  its samples are 70 ms longer
  ([a note's length](../concepts.md#a-notes-length)). A run ends at its
  last note, as long as its steps together, with no tail after (the
  tail belongs to a single note): each note fades out over 50 ms where
  the next step begins, the last one too. A note before
  a slurred one fades instead over the slur's crossfade, 70 to 110 ms by
  pitch, which ends after the slurred note starts.

## Blend

Each kind plays alone where it was recorded best: the bass flute up to
C3, the alto at F♯3, the concert flute from C4 to F♯6 and the piccolo
from C7. Between, the kind below hands over to the next over the six
semitones up to it, their harmonics averaged in dB.

## Runs

Each note of a run speaks as the flute would at its place: a tongued
note quicker than its own attack, a slurred one crossfading from the
note before over 70–110 ms by register, the next setting in before the
one before has gone. A tongued note sounding longer than 550 ms goes on
as a note of the flute's own attack, so a long note sounds the same
however it began.

## Seed

The seed draws the breath's noise and the slow wandering of the
harmonics' levels; notes of the same pitch, length and seed sound the
same. A run draws all its notes from its seed.

## Fitted to

The harmonics, attacks, delays of the overtones, flutter and breath of
the bass, alto and concert flute are fitted to the University of Iowa
Musical Instrument Samples, the piccolo's harmonics to good-sounds
(CC BY 4.0), the attacks of tongued notes and the crossfades of slurs to
the URMP dataset (CC0) and the AMT flute set (CC BY 4.0); see
[credits](../../CREDITS.md).
