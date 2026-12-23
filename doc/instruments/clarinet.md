# Clarinet

`Instrument::Clarinet`: a B♭ clarinet, a bass clarinet below D3, or the
bass or the B♭ clarinet alone, its breath heard with it, at note
loudness. Model:
`crates/chiff/src/instrument/clarinet/`, on the additive tone of `synth/`.

- **Plays**: notes and runs, tongued or slurred
  ([articulation](../articulation.md#steps-of-a-run)). No chords.
- **Options**: `sound`: `ClarinetSound::Blend`, the default, plays the B♭
  clarinet from D3 up and the bass clarinet up to G♯2, blended between;
  `ClarinetSound::Only(kind)` plays every note by one kind, whatever its
  pitch.
- **Kinds**: bass and B♭ clarinet. `ClarinetKind::range` gives each
  kind's range as fitted, as it sounds, as MIDI note numbers (60 is C4,
  69 is A4 = 440 Hz): bass C♯2–A♯5, B♭ D3–B6; for a caller choosing a
  kind per note.
- **Tonguing**: under `Join::Auto`, 0.4 of its own attack time after a
  close note, 0.4, 0.63 or 1 at a phrase's start
  ([tonguing](../articulation.md#tonguing-under-auto)). A tongued note
  alone takes `attack_fraction` of its own attack time.
- **Length**: a note ends at the length, its tone and breath faded over
  60 ms within it ([a note's length](../concepts.md#a-notes-length)). A
  run ends at its last note, as long as its steps together: each note
  fades out over 50 ms where the next step begins, the last one too. A
  note before a slurred one fades instead over the slur's crossfade,
  20 ms below A4 and 50 ms from A4 (on the bass clarinet alone from A3),
  which ends after the slurred note starts.

## Sound

Up to A4 the odd harmonics are strong and the even ones 20–40 dB below,
as in a cylindrical bore; higher up the even ones catch up and fewer
sound. Below D3, the B♭ clarinet's lowest note, a bass clarinet takes
over, alone from G♯2 down, its low notes buzzing up to the seventieth
harmonic. The attack rises (10–90 %) in about 200 ms in the bass,
110–130 ms at D3–B3, 60–100 ms at C4–B5 and 25 ms from C6; the middle partials, from
500 Hz to 2.2 kHz, set in after the fundamental. The breath is steady,
43 dB below the tone from D3 up and 36 dB below it up to G♯2, a little
stronger as the note starts, rising by 8 dB from F6 to A♯6, and only from
below the note up.

## Kinds

- **Bass**: up to G♯2 as in the blend. Above, it is some 10 dB brighter
  from 2 kHz up than the B♭ clarinet at the same pitch, speaks sooner
  (10–90 % in about 80 ms at C♯3–A4, 25 ms from G5), and all its upper
  partials set in late, not the middle ones alone.
- **B♭**: the blend's from D3 up; below, its D3 held.

The bass clarinet's slurs are the B♭ clarinet's, changing at A3, where its
clarion register begins; none of its own were recorded. Its breath is 7 dB
louder than the B♭ clarinet's; recorded, by 6 to 14 dB. Both breathe some
7 dB less than recorded, the B♭ clarinet from B4 up as much.

## Runs

Each note of a run speaks as the clarinet would at its place: a tongued
note quicker than its own attack, a slurred one crossfading from the
note before, the next setting in before the one before has gone. A
tongued note sounding longer than 550 ms goes on as a note of the
clarinet's own attack, so a long note sounds the same however it began.

## Seed

The seed draws the breath's noise and the wavering of the harmonics'
levels; notes of the same pitch, length and seed sound the same. A run
draws all its notes from its seed.

## Unlike Tontreffer

From revision 3 on the clarinet's breath differs from Tontreffer's in
values, not in code: 7 dB louder on the B♭ clarinet and 14 dB on the bass,
starting 3 dB stronger than it goes on (was 12), and on every note only
from below the note up (was above F6 alone). The tests play Tontreffer's
breath too, sample for sample. The kinds alone are chiff's own.

## Fitted to

The harmonics, attacks, the build-up of the partials and the breath are
fitted to the University of Iowa Musical Instrument Samples, the kinds
alone in [`tuning/clarinet`](../../tuning/clarinet/README.md); the attacks
of tongued notes to TinySOL (CC BY 4.0), the ChoraleBricks chorales
(CC BY 4.0), the URMP dataset (CC0) and VSCO 2 Community Edition (CC0),
the crossfades of slurs to the ChoraleBricks chorales and URMP; see
[credits](../../CREDITS.md).
