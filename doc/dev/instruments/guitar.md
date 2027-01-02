# Guitar: how it works

- **Use it:** [guitar](../../instruments/guitar.md)
- **Code:** `crates/chiff/src/instrument/guitar/`
- **Recipes:** [guitar](../../../tuning/guitar/README.md),
  [guitar-slurs](../../../tuning/guitar-slurs/README.md) and
  [guitar-palm](../../../tuning/guitar-palm/README.md): the recordings, the
  fit and how close it comes

## Strings and body

Each kind has six strings of its own, tuned E2 A2 D3 G3 B3 E4: how stiff
each is, how fast its partials fall, how bright it sounds. A note is
played on the string where it lies lowest on the neck; a chord's from the
highest down, one to a string. Where that skips a string between them, a chord of four notes or
more goes on strings with fewer gaps, if a hand can hold it there: within four frets, and
none above the fifth beside an open string (`strings_of` in `strum.rs`). So the strings of
nearly every grip of `strums` are found again from its keys alone. Not found are the upper
three or four strings of a few rare grips struck alone, as C♯°'s, and some rare chords over a
bass high on the neck: these keys lie as well one string higher. Pitches below E2 sound as on a string tuned
down. In a track the planner tunes the open strings to A4 as the session's
table tunes it (`Guitar::strung`, not public); the frets follow from each note's Hz, so they
may lie anywhere, as for just intonation.

The strings ring through the body: its lowest resonances one by one (the
air near 100 Hz and the top near 200 Hz on flat-top and classical, the top
near 170 Hz on the archtop) and many small ones above. They are kept
milder than on a real guitar, where neighbouring notes differ more in
level and tone than a caller would want.

In a track a note is plucked [in step](../planner.md#in-step) with the strings that ring.

## Strums

`Direction::Rising` is the down-stroke, from the lowest string;
`Falling` the up-stroke, from the highest.

- **With a pick** the hand speeds up as it sweeps across the strings:
  11.5, 9, 8.5, 8.5 and then 6.5 ms from one string to the next, so the
  sixth string sounds 44 ms after the first. An up-stroke is a fifth
  faster.
- **With the thumb** about 20 ms a string. This is a guess by ear.
- **A stronger stroke is a little faster**: by a seventh at a mean
  emphasis of 1, slower by as much at −1.

Leave room for the strum in the chord's length: a chord too short for
it is [`InvalidSpread`](../../errors.md#invalidspread).
`Chord::natural_offsets` gives the starts.

## Slurs

Code: `guitar/run.rs`, and `Slur` in `guitar/strings.rs`.

A finger that lands on a sounding string, or leaves it, does two things to
each partial of the new pitch:

- **Carried**: some of what the string held at that frequency sounds on,
  read between the old partials as they have died away by then.
- **Fresh**: the finger adds something of its own, a fixed number of dB
  below a pluck of the new pitch, more for a wider interval.

The new partial goes on in the phase of the old one of its number, the
fresh part a quarter of a turn from it, so that their powers add up. Only
the fresh part has the slow start and the bright first moment of a pluck.
The string passes from one pitch to the other within 3 ms; the body rings
on. A slur from a slurred note starts from that note's partials, so chains
die away as they do on a guitar.

- **Levels**: every plucked note is set to one loudness, reckoned from its
  partials. A slurred note gets the gain a pluck of its pitch would, or one
  that meets a resonance of the body would stand out over its pluck.
- **`Auto` plucks**: a guitarist slurs on purpose, and no recording at hand
  says when.
- **In a track** notes slurred together are one clip
  ([planner](../planner.md#slurs-on-the-guitar)), at the level its first note has alone, so
  that up to the first slur it is that very note. Each has its own emphasis: a stronger
  hammer-on is brighter.
- **Played live** a string is slurred on [from its state](../live.md#on-the-guitar).
- **No noise of the finger** on the fretboard: none stood out in the
  recordings looked at.

## Palm mutes

Code: `guitar/palm.rs`.

The palm does two things to each partial, both by its Hz alone: it falls faster, and it
starts softer. Neither string nor fret made a difference worth a number in the recordings.

- **Firmness**: up to 50 % both grow in proportion, to the middle player's (`USUAL`); from
  there to 100 % on to the two firmest players' (`FIRM`), the losses by their ratio.
- **Level**: a muted sound takes the gain of the same sound open, which is rendered along
  with it to find that. Set to note loudness by itself, its start would be up to twice as
  strong as an open stroke's beside it.
- **Whose it is**: a note's or a chord's, not the guitar's, as players mute single strokes.
  In a track of strums the palm lies on all strings, so one that is firmer than that of a
  stroke still ringing stops it (`Struck::silences` in `plan/rules.rs`); a harmony leaves the
  others alone, as a thumb muting its bass does.
- **In a track** the loudness of a muted note is estimated from two small tables (`MUTED` in
  `plan/loudness.rs`), measured on chiff's own notes.
- **No click of the pick**: recorded, some of it is left under the palm; here it is dulled
  with the partials ([how much](../../../tuning/guitar-palm/README.md#where-chiff-differs)).
- **Nylon and the archtop** are muted as the steel-string flat-tops recorded.

## Emphasis

[Emphasis](../../articulation.md#emphasis) changes the tone, not the level: a
gentle pluck (−1) is duller, by 11 dB at 600 Hz and 16 to 20 dB from
1 kHz up, a strong one (1) brighter, by 7 dB at 1 kHz and 16 dB at
6.5 kHz. The faint rustle of the finger follows, 6 dB louder at 1 against
the string and 16 dB softer at −1, and a string plucked gently slips off more
slowly.

## Attack

The attack is the string's own, with the pick as with the finger. The body takes some 10 ms to sound in full: up to 1.5 kHz a
partial starts at 0.4 of its level, above 6 kHz at 0.7. The partials above
1.5 kHz start brighter than they go on, by 5 dB at 5.6 kHz, for some 50 ms.
A pick makes no noise of its own; it is brighter than a finger, by 5 dB at
600 Hz and 8 to 10 dB from 1 kHz up.

## Note ends

`Sound::Release` is what sounds of a note let go: a hand stops the
string, which falls by 20 dB within about 80 ms, and the body rings out.
The hand itself is barely heard. In a
track of `Style::Strums` a string is stopped where a stroke strikes it again
([planner](../planner.md#strums)).

## History

A swing of a string that has fallen a millionth below the force of its
pluck is left out, and from revision 4 on the body is silent once its
resonances have died away after the last one: the samples are 0 from
there, where before they went on far below anything a sample can hold. A
long note that has died away renders as fast as its start.
