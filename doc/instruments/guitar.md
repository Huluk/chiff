# Guitar

`Instrument::Guitar`: an archtop, a western flat-top or a classical
guitar, each string plucked by a pick or a fingertip, alone or strummed
in a chord, at note loudness. Model: `crates/chiff/src/instrument/guitar/`.

- **Plays**: notes and strummed chords
  ([articulation](../articulation.md#chords)), each string with its own
  attack, and lets both go ([release](#note-ends)). No runs or tonguing.
- **Options**: `kind`, `ArchTop` (steel strings), `FlatTop` (steel, the
  default) or `Classical` (nylon); `attack`, pick or finger. With no
  attack (the default) a note alone is plucked with a finger, and the kind
  chooses a strum's: a pick on steel, the thumb on nylon.
- **Emphasis**: how strongly a string is plucked
  ([below](#emphasis)).
- **Length**: ends at the length (one sample short where the sample
  count at half the rate is odd): the strings are damped 160 ms before
  it, the body rings out ([a note's length](../concepts.md#a-notes-length)).

## Strings and body

Each kind has six strings of its own, tuned E2 A2 D3 G3 B3 E4: how stiff
each is, how fast its partials fall, how bright it sounds. A note is
played on the string where it lies lowest on the neck; a chord's from the
highest down, one to a string. Pitches below E2 sound as on a string tuned
down.

The strings ring through the body: its lowest resonances one by one (the
air near 100 Hz and the top near 200 Hz on flat-top and classical, the top
near 170 Hz on the archtop) and many small ones above. They are kept
milder than on a real guitar, where neighbouring notes differ more in
level and tone than a caller would want.

A swing of a string that has fallen a millionth below the force of its
pluck is left out, and from revision 4 on the body is silent once its
resonances have died away after the last one: the samples are 0 from
there, where before they went on far below anything a sample can hold. A
long note that has died away renders as fast as its start.

## Highest pitch

See the [table of highest pitches](README.md#highest-pitch).

## Strums

`Direction::Rising` is the down-stroke, from the lowest string;
`Falling` the up-stroke, from the highest.

- **With a pick** the hand speeds up as it sweeps across the strings:
  11.5, 9, 8.5, 8.5 and then 6.5 ms from one string to the next, so the
  sixth string sounds 44 ms after the first. An up-stroke is a fifth
  faster.
- **With the thumb** about 20 ms a string. This is a guess by ear, as no
  recording labelled as a strum with the fingers was at hand.
- **A stronger stroke is a little faster**: by a seventh at a mean
  emphasis of 1, slower by as much at −1.

Leave room for the strum in the chord's length: a chord too short for
it is [`InvalidSpread`](../errors.md#invalidspread).
`Chord::natural_offsets` gives the starts.

## Emphasis

[Emphasis](../articulation.md#emphasis) changes the tone, not the level: a
gentle pluck (−1) is duller, by 11 dB at 600 Hz and 16 to 20 dB from
1 kHz up, a strong one (1) brighter, by 7 dB at 1 kHz and 16 dB at
6.5 kHz. The faint rustle of the finger follows, 6 dB louder at 1 against
the string and 16 dB softer at −1, and a string plucked gently slips off more
slowly.

## Attack

The attack is the string's own, with the pick as with the finger, as in
Meta's recordings of both; on the archtop too, whose own recording was not
followed there. The body takes some 10 ms to sound in full: up to 1.5 kHz a
partial starts at 0.4 of its level, above 6 kHz at 0.7. The partials above
1.5 kHz start brighter than they go on, by 5 dB at 5.6 kHz, for some 50 ms.
A pick makes no noise of its own; it is brighter than a finger, by 5 dB at
600 Hz and 8 to 10 dB from 1 kHz up.

## Accents

The accented string and every string of the same pitch are set going
`boost_db` stronger ([accents](../articulation.md#accents)).

## Note ends

`Sound::Release` is what sounds of a note let go: a hand stops the
string, which falls by 20 dB within about 80 ms, and the body rings out.
The hand itself is barely heard ([to do](../roadmap.md#later-versions)). In a
track of `Style::Strums` with `NoteEnd::Release` the next stroke stops
all strings of the one before.

## Seed

Seed 0, the default, is the middle of all that varies. Any other seed
draws a stroke's own: its speed, each gap, each string's level, where the
hand plucks, how the high partials start, the noise of a finger. The same
seed always gives the same sound, at the same loudness and length. For
strums that differ from one another give each its own seed, or let a track
do so (`Variation::PerSound`).

## Fitted to

- The flat-top's strings, body, attack and emphasis: Meta Open Sound's
  steel-string guitar (CC0), 375 notes on known strings at three
  strengths.
- The archtop's strings and body: Shinyguitar (Karoryfer Samples, CC0). Its
  fundamentals below 140 Hz are far weaker than chiff's, which are kept so
  that low notes are heard at their pitch. How strings let go is from its
  releases, for all three kinds.
- The classical guitar's strings and attack: Meta Open Sound's nylon-string
  guitar (CC0), its strings' losses also from the guitar of the University
  of Iowa Musical Instrument Samples (free to use without restrictions);
  its body's resonances also from the taps on 63 guitars of Robert Mores'
  archive (CC BY 4.0).
- The pick's strums: GuitarSet (CC BY 4.0), 974 strokes by six players,
  and chords by NoiseCollector (Freesound, CC BY 3.0).
- Emphasis is measured on steel strings and taken over for nylon.

How it was done and how close it comes:
[tuning/guitar](../../tuning/guitar/README.md). The values are fitted to
these recordings; the recordings themselves are not part of chiff. See
[credits](../../CREDITS.md).
