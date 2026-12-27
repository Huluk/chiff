# Cello

`Instrument::Cello`: a cello, bowed, at note loudness. New: its sound will still
change. Model: `crates/chiff/src/instrument/cello/`.

- **Plays**: notes and runs ([articulation](../articulation.md#steps-of-a-run)).
  No chords, and no tracks yet but of single notes.
- **Options**: `vibrato`, a share of a cellist's usual one from 0 to 1, the
  default: around ±18 cents on the lowest notes to ±26 from A4 up, at around
  5.6 Hz, each note its own, setting in within 100 ms of a note's start and grown
  after 250 ms more. In a slur the hand swings on. The open C string does not
  swing.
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
- **Bow**: swells by some 4 dB over the first 280 ms, wanders by a few dB, falls
  towards its end and is eased before it turns or leaves; pressed harder, it
  brings out the upper partials more. A string starts flat and rough, for some
  40 ms.
- **Wood**: 42 resonances that the string drives through the bridge. As they stay
  where they are while the pitch swings, a vibrato moves every partial's level by
  itself. The wood rings on across the notes of a run.
  Between and above them, from 600 Hz, 144 finer ones drawn at random, too close
  to be told apart in the recordings: they make each partial shimmer by itself.
- **Edge**: the partials above 2.8 kHz flare up and fade by themselves, more in
  one note than in another, and most just before the bow turns.
- **Looseness**: from about 1.3 kHz and the fifth on, each partial comes and
  goes by itself, in a phase of its own; moving as one, they buzz.
- **Squeak**: thin wavering lines near 5.7 and 7.4 kHz, at no multiple of the
  pitch, that come and go.
- **Hair**: noise as the string slips, once a period, through the same wood; more
  as the bow catches the string, and as it turns.

The piano's board has only resonances drawn at random, one like another; the
cello's strongest are its own, measured.

## Fitted to

The strings, the wood and the hair to the cello of the University of Iowa Musical
Instrument Samples, recorded without a room: 228 notes, mf and ff. What the notes
of all four strings share by frequency is the wood's, what they share by harmonic
the string's. That cello is brighter than two others, of TinySOL (CC BY 4.0) and of
URMP (CC0): the one played is as dark as that of URMP. The bow's swell, wander and
turns, the edge, the looseness, the squeak and the hair are set by hand
after URMP, the vibrato somewhat wider than there. See [credits](../../CREDITS.md).

**Not reproducible yet**: the fit was made by scripts outside this repository.
Before a release it needs a recipe, `tuning/cello`.
