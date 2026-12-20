# Clarinet

`Instrument::Clarinet`: a B♭ clarinet, a bass clarinet below D3, its
breath heard with it, at note loudness. Model:
`crates/chiff/src/instrument/clarinet/`, on the additive tone of `synth/`.

- **Plays**: notes and runs, tongued or slurred
  ([articulation](../articulation.md#steps-of-a-run)). No chords.
- **Options**: none.
- **Tonguing**: under `Join::Auto`, 0.4 of its own attack time after a
  close note, 0.4, 0.63 or 1 at a phrase's start
  ([tonguing](../articulation.md#tonguing-under-auto)). A tongued note
  alone takes `attack_fraction` of its own attack time.
- **Length**: a note ends at the length, its tone and breath faded over
  60 ms within it ([a note's length](../concepts.md#a-notes-length)). A
  run ends at its last note, as long as its steps together: each note
  fades out over 50 ms where the next step begins, the last one too. A
  note before a slurred one fades instead over the slur's crossfade,
  20 ms below A4 and 50 ms from A4, which ends after the slurred note
  starts.

## Sound

Up to A4 the odd harmonics are strong and the even ones 20–40 dB below,
as in a cylindrical bore; higher up the even ones catch up and fewer
sound. Below D3, the B♭ clarinet's lowest note, a bass clarinet takes
over, alone from G♯2 down, its low notes buzzing up to the seventieth
harmonic. The attack rises (10–90 %) in about 200 ms in the bass,
110–130 ms at D3–B3, 60–100 ms at C4–B5 and 25 ms from C6; the middle partials, from
500 Hz to 2.2 kHz, set in after the fundamental. The breath is steady,
50 dB below the tone, a little stronger as the note starts, and rising
by 8 dB from F6 to A♯6.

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

## Fitted to

The harmonics, attacks, the build-up of the partials and the breath are
fitted to the University of Iowa Musical Instrument Samples; the attacks
of tongued notes to TinySOL (CC BY 4.0), the ChoraleBricks chorales
(CC BY 4.0), the URMP dataset (CC0) and VSCO 2 Community Edition (CC0),
the crossfades of slurs to the ChoraleBricks chorales and URMP; see
[credits](../../CREDITS.md).
