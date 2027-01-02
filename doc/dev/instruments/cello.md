# Cello: how it works

- **Use it:** [cello](../../instruments/cello.md)
- **Code:** `crates/chiff/src/instrument/cello/`
- **Recipe:** [cello](../../../tuning/cello/README.md): the recordings, the fit and how close it comes;
  [cello-pizzicato](../../../tuning/cello-pizzicato/README.md) for the plucked strings

A melody (`Style::Melody`) is rendered in passages (`passage.rs`), each a phrase or more:
[the planner](../planner.md#placements-and-the-mix) says why and where.

## Sound

- **String**: one period of its swing, read over and over at the pitch of the
  moment, by the string the note lies on: C, G, D or A, each up to just below the
  next open one. In a track the planner tunes them to A4 as the session's table tunes it. It starts and rings on duller than it goes on.
- **Phrasing** (`phrase.rs`): a melody of more than one bow is led by its notes, after
  published rules; the seed moves a bow's level by 0.6 dB at most. Leaps, long notes
  and rests, weighed as in the Local Boundary Detection Model, part it into phrases
  of about 6 s. A phrase grows to its climax, the highest note from 35 to 90 % of it,
  and falls to either end by 7 dB, as a parabola; higher notes are stronger, by 3 dB
  an octave. A bow grows by up to 7 dB into the next, after the climax by up to 4;
  the last of a phrase fades by 5 to 10 dB. A detached one, with most around it
  parted by rests or repeating a short pitch, is at its fullest after 90 ms and
  fades by 11 dB. A bow that starts on the held upper or lower note of an ornament, one
  leaned on or a trill, is at its fullest after a fifth and stays so, the notes after being
  softer by themselves: growing as the others do, it made the note leaned from the weakest
  and its resolution an accent. Its fullest lies below another's by half of what that
  grows by, or the ornament stood out by up to 8 dB from the note before.
- **Bow**: a note alone speaks at once, is at its fullest about a fifth of the
  way and falls from there.
  It wanders by a few dB, trembles a little all the time and is eased before it turns or leaves; pressed harder,
  it brings out the upper partials more. A string starts a little flat, for some
  40 ms.
- **Wood**: 35 resonances that the string drives through the bridge. As they stay
  where they are while the pitch swings, a vibrato moves every partial's level by
  itself. The wood rings on across the notes of a melody.
  Some 200 finer resonances up to 2.6 kHz, drawn at random, ring on after those
  for about a tenth of a second: the body. They are faint up to 200 Hz, where a gap
  between two would swallow a note's fundamental.
- **Changes**: as the bow turns, leaves or catches the string, it slips unevenly
  for some 50 ms, one period unlike the next, which scratches at its own pitch.
  How much, how long and when is each change's own. The string's swing goes on
  from the old note into the new one.
  In a rest of up to 300 ms within a melody the bow stays on the string, held lightly
  and brushed, and is back up to 35 ms before the next note: a dip, no silence.
- **Edge**: the partials above 2.8 kHz flare up and fade by themselves, more in
  one note than in another, and most just before the bow turns.
- **Looseness**: from about 1 kHz and the fourth on, each partial comes and
  goes by itself, in a phase of its own; moving as one, they buzz.
- **Squeak**: thin wavering lines near 5.7 and 7.4 kHz, at no multiple of the
  pitch, that come and go.
- **Hair**: noise as the string slips, once a period, through the same wood; more
  as the bow catches the string, and as it turns.

## Two strings

A harmony (`Style::Harmony`) is one cello: `plan/together.rs` makes moments of it, each
from one start of notes to the next, `hand.rs` finds the strings, `together.rs` the
bows, and `bow.rs` (`play_together`) renders them.

- **Strings**: of all ways to play the whole track, the one with the hand lowest, by
  dynamic programming over the moments. A note keeps its string for as long as it sounds.
  Two notes lie on neighbouring strings, two fingers 4 semitones apart at most, 5 with
  the thumb on the strings, from 7 above the open string on; an open string needs none.
  The lower note lies on the higher string only where the hand would else go 10
  semitones higher. This model of the hand is by judgement, held against no cellist.
- **Line**: what starts at each moment, its highest note or that of the given line, is
  the melody that the bow is phrased and turned by, as in `Style::Melody`, but that the
  bow turns for a pitch struck again on either string, and stays for a note that
  started on it and ends within 2 s of its start. Who leads is another matter: of all
  that sounds then, the given line, else the highest.
- **One bow**: the strings share the arm, its tremble and its strays, and the hand its
  vibrato, both drawn from the line's note and counted from the bow's start, also where
  a string comes in later. What a string does by itself (its scratch, its strays of
  pitch, its edge) is its own.
- **The other string**: under a lead it is 6 dB softer, and has half of the bow's swell
  around its mean and half of the scratch and the hiss as the bow catches, turns or leaves
  (`CALM`). Without a lead both strings are alike.
- **One body**: both strings drive the same wood. With the other
  string still 3 dB under, two notes peaked at up to 0.97 in one of 40 tunes of random
  intervals, where a melody does at 0.68; a clip above 0.89 is turned down whole.
- **Broken chords**: a chord of three or four becomes two notes of the line on one bow, the
  lower strings and then the top two, which are on time. The first lasts 150 ms (`BREAKS`),
  each string 3 dB under a note alone, and is phrased and drawn as the second, or the bow
  would be led by a leap that no tune has. Then the lower notes are over: a note that
  starts later sounds with the top two only. All fingers have to reach each other.
- **Ringing**: a string left rings on by its own time, and fades where it is bowed again.
- **One by one**: a harmony without two notes at once is the melody, sample by sample.

The piano's board has only resonances drawn at random, one like another; the
cello's strongest are its own, measured.

## Pizzicato

`pizzicato.rs`, on the plucked strings of `synth/plucked.rs`, which are [the
harp's](harp.md#strings) too: each string is one recorded, its partials drawn half way to
those of its neighbours on the same string of the cello, and a note plays the nearest,
tuned to its pitch. So a note has the beats and the decay of a
real pluck. Five things differ from the harp:

- **Body**: no board is driven. Seven resonances from 94 to 509 Hz, the same whatever the
  note, ring with each pluck (`plucks::TAPS`), as loud against the string as on the median
  recorded pluck, and somewhat louder with a stronger one. How loud they are in
  a single recording hardly hangs on how strongly the string pulls at them, so they are
  tapped, not driven.
- **Wood**: that of the bowed cello, in place of the recorded one's, which
  sounded as if the microphone were inside
  ([how](../../../tuning/cello-pizzicato/README.md#wood)). Each partial and resonance has
  it in its level.
- **Start**: the string slips off within 6 ms up to A3 and 1.5 ms from A4 up. The partials
  keep their levels there: on the harp quick ones are turned
  down to keep the peak low, here they are first turned against each other in phase.
  Without that the finger's snap, 500 Hz to 3 kHz, was 5 to 15 dB too soft.
- **Chords** (`GAP`) roll 20 ms from string to string, as a thumb crosses them: a guess.
- **Kind**: `InstrumentKind::PluckedCello`, apart from the bowed one. Most rules of the
  planner go by the kind, and a plucked note is joined, ended and repeated as a guitar's.
  It gives the two a revision each as well. A plucked note inside a bowed
  track would need the technique on `TrackNote`; until then it is two tracks.

The open strings do not ring along, and there is no vibrato, slur, snap (Bartók)
pizzicato or harmonic.
