# Harp

`Instrument::Harp`: a concert harp or a [folk harp](#folk-harp), each
string plucked by a fingertip, alone or rolled in a chord, at note loudness. Model:
`crates/chiff/src/instrument/harp/`, on the plucked and modal strings of
`synth/`.

- **Plays**: notes and chords ([articulation](../articulation.md#chords)),
  each string with its own attack. No runs or tonguing.
- **Options**: `kind`, `Concert` (the default) or `Folk`
  ([below](#folk-harp)).
- **Length**: a string rings for the length, then a hand stops it, over
  300 ms ([release](#release),
  [a note's length](../concepts.md#a-notes-length)).

## Folk harp

`HarpKind::Folk` has strings and a body of its own, fitted to one folk harp,
C2 to G♯6; outside that range its values are held. Against the concert harp:

- its small body hardly radiates the fundamentals below C3 and is strongest
  around 250 Hz, so low notes have less depth;
- the partials above 2 kHz are stronger, by some 5 to 13 dB in the bass and
  9 to 20 dB from 4 kHz on in the treble, and so are the even ones in the bass;
- the body knocks as a string slips off the finger: 14 resonances from 170 Hz to
  1 kHz, the same for every string, 17 dB below it and falling by 1/e in 42 ms.

A left hand made up for it plays [open fifths](../planner.md#left-hand) unless
told otherwise. Rolls, accents and the seed are as on the concert harp. Its fundamentals below
C3 are some 10 dB stronger than recorded, to keep the pitch of low notes clear.

## Decay

A fundamental falls quickly at first and slower after, as one of the two ways a
string swings drives the body more than the other: by 2.5 dB more on the folk
harp, from G3 up, and by 4.5 dB on the concert harp, to 1/e of that within
60 ms. Notes that follow closely stand out against those still ringing.

## Rolls

The natural roll is a guess, not a fit: no recording of rolled chords
is at hand to measure. A finger plucks one string after another, 35 ms
apart, slower than a pick sweeps across a guitar's strings, each string
up to 5 ms early or late by its place in the roll so that it does not
sound mechanical. The last of n strings starts (n − 1) × 35 ms after the
first, give or take 5 ms (280 ms for 9 notes). A falling roll is the
rising one mirrored: the same starts in reverse.

Rolls can be long, so leave room for the roll in the chord's length: a
chord too short for it is [`InvalidSpread`](../errors.md#invalidspread).
`Chord::natural_offsets` gives the starts.

## Release

`Sound::Release` is what sounds of a note or a chord let go: the hand stops the
strings, which fall by 20 dB within about 65 ms, all pitches and partials alike,
and the folk harp's body rings out. A chord's strings are stopped at once; one not
yet plucked by then stays silent. In a track each note is
stopped at its written end, so write a string that is to ring on as long as it
rings. Left hands made up by [`chiff::arrange::left_hand`](../planner.md#left-hand) in
`Broken` and `OpenFifths` are written so.

Both harps share the time, 28 ms to 1/e. It is measured on one harp, from C3 up;
lower strings, longer and heavier, are assumed to stop as fast. Left out: the
touch of the hand, and the faint sound that stays in the recordings some 20 dB
down, from the room and the strings still open.

## Accents

The accented string and every string of the same pitch are plucked
`boost_db` stronger ([accents](../articulation.md#accents)).

## Seed

The harp has no random parts, so the seed changes nothing: its roll's
unevenness is fixed by place, and the rustle of its strings depends on
the pitch alone.

## Fitted to

How strings are stopped is measured for both harps on 656 partials in the
recordings of HARPSET (Lucía Mena García, 2026, CC BY 4.0).

The strings' decays, losses, softening, strike points and inharmonicity
and the fingertip's release are fitted to the concert harp of the
Versilian Community Sample Library (CC0). The folk harp is fitted to that
library's folk harp (CC0) by its [recipe](../../tuning/harp/README.md). See
[credits](../../CREDITS.md).
