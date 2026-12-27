# Cello

`Instrument::Cello`: a cello, bowed, at note loudness. New: its sound will still
change. Model: `crates/chiff/src/instrument/cello/`.

- **Plays**: notes and runs ([articulation](../articulation.md#steps-of-a-run)).
  No chords, and no tracks yet but of single notes.
- **Options**: `vibrato`, a share of a cellist's usual one from 0 to 1, the
  default: ±11 cents on the lowest notes to ±17 from A4 up, at 5.7 Hz, setting
  in 120 ms after a note starts and grown after 350 ms more. The open C string
  does not swing.
- **Bows**: a note of a run slurred to the one before stays on its bow, the
  finger taking 28 ms to the new pitch; any other turns the bow, and the string
  swings the other way. Under `Join::Auto`, a note is slurred where it or the one
  before is shorter than 180 ms. A tongued onset is a bow that catches the string
  sooner.
- **Length**: a note is bowed for the length; the string and the wood ring on for
  600 ms.

## Sound

- **String**: one period of its swing, read over and over at the pitch of the
  moment, by the string the note lies on: C, G, D or A, each up to just below the
  next open one. It starts and rings on duller than it goes on.
- **Wood**: 42 resonances that the string drives through the bridge. As they stay
  where they are while the pitch swings, a vibrato moves every partial's level by
  itself. The wood rings on across the notes of a run.
- **Hair**: noise as the string slips, once a period, through the same wood.

The piano's board has resonances drawn at random, one like another; the cello's
are its own, measured.

## Fitted to

The strings, the wood and the hair to the cello of the University of Iowa Musical
Instrument Samples, recorded without a room: 228 notes, mf and ff. What the notes
of all four strings share by frequency is the wood's, what they share by harmonic
the string's. That cello is brighter than two others, of TinySOL (CC BY 4.0) and of
URMP (CC0): the one played lies between the three. Vibrato and turns of the bow
are set by hand after URMP. See [credits](../../CREDITS.md).

**Not reproducible yet**: the fit was made by scripts outside this repository.
Before a release it needs a recipe, `tuning/cello`.
