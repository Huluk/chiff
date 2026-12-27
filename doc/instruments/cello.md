# Cello

`Instrument::Cello`: a cello, bowed, at note loudness. New: its sound will still
change. Model: `crates/chiff/src/instrument/cello/`.

- **Plays**: notes and runs ([articulation](../articulation.md#steps-of-a-run)).
  No chords, and no tracks yet but of single notes.
- **Options**: `vibrato`, a share of a cellist's usual one from 0 to 1, the
  default: around ±15 cents on the lowest notes to ±22 from A4 up, half to
  twice that from note to note, at around 5.6 Hz, no swing quite like the next, setting in within 100 ms of a note's start and grown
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
- **Bow**: from rest it speaks at once, is at its fullest about a fifth of the
  way and falls from there; where it turns, it swells by some 4 dB over 280 ms.
  It wanders by a few dB, trembles a little all the time and is eased before it turns or leaves; pressed harder,
  it brings out the upper partials more. A string starts a little flat, for some
  40 ms.
- **Wood**: 35 resonances that the string drives through the bridge. As they stay
  where they are while the pitch swings, a vibrato moves every partial's level by
  itself. The wood rings on across the notes of a run.
  Some 200 finer resonances up to 2.6 kHz, drawn at random, ring on after those
  for about a tenth of a second: the body. They are faint up to 200 Hz, where a gap
  between two would swallow a note's fundamental.
- **Changes**: as the bow turns, leaves or catches the string, it slips unevenly
  for some 50 ms, one period unlike the next, which scratches at its own pitch.
  How much, how long and when is each change's own. The string's swing goes on
  from the old note into the new one.
  In a rest of up to 300 ms within a run the bow stays on the string, held lightly
  and brushed, and is back up to 35 ms before the next note: a dip, no silence.
- **Edge**: the partials above 2.8 kHz flare up and fade by themselves, more in
  one note than in another, and most just before the bow turns.
- **Looseness**: from about 1 kHz and the fourth on, each partial comes and
  goes by itself, in a phase of its own; moving as one, they buzz.
- **Squeak**: thin wavering lines near 5.7 and 7.4 kHz, at no multiple of the
  pitch, that come and go.
- **Hair**: noise as the string slips, once a period, through the same wood; more
  as the bow catches the string, and as it turns.

The piano's board has only resonances drawn at random, one like another; the
cello's strongest are its own, measured.

## Fitted to

The strings to the cello of the University of Iowa Musical Instrument Samples,
recorded without a room: what its 228 notes share by harmonic, string by string,
and not by frequency. The wood to the cello of URMP (CC0), 507 notes of four
pieces: what they share by frequency, given those strings. The bow's swell, wander
and turns, the edge, the looseness, the squeak and the hair are set by hand after
the same cellist, the vibrato somewhat wider than there. All of it stands in the
[recipe](../../tuning/cello/README.md), which compares chiff with that cellist. See
[credits](../../CREDITS.md).
