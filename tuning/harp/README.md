# tune-harp

The harp's recipe: every string of both harps, how much plucks of one string
differ, what an emphasis changes, and how fast strings fall that a hand stops.

Level: **fitted by this recipe.** `emit --refit` writes
`crates/chiff/src/instrument/harp/strings.rs` from the recordings and
[`inputs.toml`](inputs.toml), and `check` compares the two again. By hand or by
ear, each with who, when and why in `inputs.toml`:

- how weak a fundamental may be, and how far a string is drawn to its neighbours
  (`[limits]`);
- how far an emphasis goes beyond the recorded strengths (`[limits]`), from how many Hz
  up it brightens, `BRIGHTER_FROM`, and how much sooner the string slips off,
  `SLIPS_SOONER`, both in `crates/chiff/src/synth/plucked.rs` (`[fixed]`);
- how long a string takes to slip off the fingertip, `SLIPS`, and how loud the
  board rings, `BOARD_DB`, both in `crates/chiff/src/synth/plucked.rs`
  (`[fixed]`);
- how a chord is rolled, and how much rolls differ: `GAP`, `SPEED`, `APART`,
  `LEVEL` and `PINCHED` in `crates/chiff/src/instrument/harp/roll.rs` (`[fixed]`), by guess and
  by ear, as no recording of rolled chords was at hand.

`STOPPED` in `crates/chiff/src/instrument/harp/mod.rs` is rounded from the fit.
`check` fails where any of these differs from chiff's.

## Data

| corpus | what | licence |
|---|---|---|
| `etherealwinds-harp` | a folk harp: 58 keys, C2 to A6, 2 strengths, 2 takes of each | CC BY 4.0 |
| `vcsl-concert-harp` | 45 notes on 23 keys, E1 to F7, up to 3 strengths | CC0 |
| `harpset` | 35 recordings of 13 pieces, with scores; only stopped strings | CC BY 4.0 |

The files of the first two are named an octave below what they sound: `C1` is C2.
The folk harp of the Versilian Community Sample Library (CC0), used before, is
the first take of every other key of it.

## Stages

```sh
cargo run -p tune-harp --release -- fetch     # into the cache, 270 MB
cargo run -p tune-harp --release -- measure
cargo run -p tune-harp --release -- fit       # the values against chiff's
cargo run -p tune-harp --release -- check     # the same, within the tolerances
cargo run -p tune-harp --release -- report    # and how far notes start from the recorded ones
cargo run -p tune-harp --release -- emit --refit   # strings.rs
```

For listening:

```sh
cargo run -p tune-harp --release -- play out.wav folk 60:1500 60:1500:1 48+55+64:3000:-0.5
```

The fit hears chiff's own notes to tune and level the strings, so after a change
of the plucked string or the board in chiff, `emit --refit` anew.

## Strings

`src/partials.rs` takes each recorded note apart, its channels averaged:

- its onset is where it is half as loud as it gets;
- each partial up to 10.5 kHz is looked for near where the string's stiffness puts
  it, then followed for up to 1.1 s, or until it has fallen by 38 dB;
- a matrix pencil finds the one or two swings it consists of, each with its pitch
  and loss; two that are too much alike to tell apart count as one, and a partial
  too short to follow falls by a set loss;
- the sizes and phases of all swings are fitted at once to the first 0.6 s, by
  least squares.

`src/strings.rs` and `src/lib.rs` make strings of them. Of each key the medium
notes are taken, else the softer, else the stronger ones:

- a string is its first take, its partials' levels (60 ms after the onset) and
  losses moved to the mean of all takes;
- then each is moved half way to the mean of the strings less than 6 semitones off,
  the nearest counting most, by at most 15 dB. Recorded, a string differs from the
  next by about 8 dB in a partial, and two plucks of one by 4.5 to 5; drawn half
  way, neighbours differ by about 4.6.

Swings 60 dB below the loudest are left out. The
fundamental is raised to the limit. Quick swings (gone by half within some 50 ms) are
turned down until the note's peak lets it be as loud as others, with 1.2 dB to spare
for plucks that peak higher; where 50 steps are not enough, all but the
fundamental's stronger swing. Then the string is
tuned until chiff's pitch detector hears chiff's note at its pitch, and set to one
loudness.

## Plucks

`VARIES` and `FADES` say how much one pluck of a string differs from another, from
the two takes of each key and strength of the folk harp, 116 pairs. Of each partial
that both have above -45 dB, the differences in level and in the logarithm of the
loss are taken, and their quartiles read as those of a normal distribution, so that
partials taken apart wrongly hardly count:

| partial | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | above |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| dB | 0.4 | 2.3 | 2.8 | 3.4 | 4.1 | 4.1 | 4.1 | 4.6 | 3.7 | 3.4 | 3.2 | 5.3 | 5.3 |

Losses differ by 19 %. The partials vary nearly independently (correlations mostly
0.1 to 0.3), so chiff draws each by itself, two standard deviations off at most.
`chiff-tune verify harp` with 16 seeds, 1728 notes: 7 were 3 to 4.6 cents off, one
0.1 LU too quiet and the fundamentals of two weaker than wanted; in 1 %, all below
E3, the pitch detector took more than 2 % of the frames for another pitch. The concert harp has one take of each
note and is given the same.

## Emphasis

`BRIGHTER` and `SOONER` say what a strong pluck changes against a medium one, from
the strings recorded at both strengths: 58 of the folk harp, two takes each, and 19
of the concert harp, on which the strong ones are 7 dB louder at the median. The
folk harp's files are levelled, so theirs is not known. Of each partial above
-38 dB in both, the level against the note and the logarithm of the loss are
compared, and medians taken over both harps:

| semitones above the string, or above 400 Hz | 0 | 12 | 24 |
|---|---|---|---|
| louder, recorded, dB | 0 | 3.8 | 4.1 |
| louder at an emphasis of 1, dB | 0 | 11.3 | 12.3 |

| note | B3 | B4 | B5 | B6 | B7 |
|---|---|---|---|---|---|
| falls so many times as fast | 1.8 | 1.7 | 1.4 | 1.2 | 1.1 |

Higher partials are left out of the levels, as what is recorded of them is mostly
noise; they are taken to change as those at 24 semitones.

- **Both harps agree**: the fundamental falls faster in the strong layer on 16 of 19 strings
  of the concert harp and 48 of 58 of the folk harp, and at most the levels differ by 4
  and 5 dB.
- **A single string says little**: a partial changes by 6 dB either way between the
  layers, as the finger never plucks at the same place twice. Held back from the fit,
  strings are 5 % nearer with the levels than without, and 20 % with the losses. How
  high the brightening starts hardly matters (`report` compares).
- **1 goes further than recorded.** The layers are a forte and a mezzo-forte; 1 is a
  fortissimo. The levels go three times as far (`strong_times`; twice was heard as far too
  little), the losses as far as recorded, or a note would ring nearly three times as long at −1 as at 0.
- **The start** is sharper at 1 and softer at −1 by a judgement (`slips_sooner`), not by
  the fit: strong plucks start brighter on both harps.
- **−1 is mirrored, not measured.** Only three strings of the concert harp are recorded
  softly, all but one at the very top and 20 dB down, too few and too near the noise
  to tell.

## Slip

`report` compares the starts of chiff's notes with the recorded ones: the levels in
24 bands of a third of an octave from 40 Hz up, in the 80 ms from 20 ms before the
onset, as the RMS difference in dB, the median over the keys of a range:

| harp | keys from | 3 ms | 6 ms | 10 ms | 12 ms | 15 ms | 25 ms |
|---|---|---|---|---|---|---|---|
| concert | 28 | 8.5 | 7.9 | 8.0 | 7.9 | 7.8 | 7.8 |
| concert | 45 | 4.1 | 2.6 | 2.7 | 2.5 | 2.4 | 2.5 |
| concert | 53 | 4.5 | 4.5 | 3.5 | 3.5 | 4.3 | 6.5 |
| concert | 59 | 6.0 | 4.8 | 5.3 | 5.8 | 6.9 | 7.9 |
| concert | 65 | 4.6 | 6.1 | 8.2 | 8.7 | 9.2 | 11.0 |
| concert | 71 | 16.5 | 17.0 | 17.1 | 17.2 | 17.4 | 17.7 |
| folk | 28 | 5.8 | 5.3 | 5.7 | 5.9 | 5.9 | 5.8 |
| folk | 45 | 5.7 | 4.6 | 4.6 | 4.9 | 4.8 | 4.5 |
| folk | 53 | 6.7 | 6.1 | 6.1 | 6.5 | 7.1 | 9.1 |
| folk | 59 | 5.1 | 4.5 | 4.0 | 4.5 | 5.5 | 6.8 |
| folk | 65 | 4.0 | 5.9 | 7.8 | 8.8 | 9.5 | 9.8 |
| folk | 71 | 9.0 | 9.9 | 12.0 | 12.5 | 13.1 | 13.3 |

From C5 up the recordings start with a low thump that chiff lacks.

## Release

How fast a stopped string falls (`STOPPED` in
`crates/chiff/src/instrument/harp/mod.rs`) is measured by `src/stops.rs` on the
recordings of [HARPSET](https://doi.org/10.5281/zenodo.18282225) (CC BY 4.0), one
harp:

- partials 1 to 8 of each pitch in the score, A4 at 442 Hz, each through a 30 ms
  Hann window;
- a stop is a fall of at least 15 dB, 13 of them within 50 ms, from a steady level
  (within 5 dB over the 80 ms before) that stays down for 60 ms; a partial two pitches share counts once;
- its time to 1/e comes from the time between 3 and 15 dB down, corrected for what
  the window adds.

| Hz | partials | time to 1/e, ms: 10, 25, 50, 75, 90 % |
|---|---|---|
| 131 to 200 | 22 | 9, 12, 27, 43, 68 |
| 200 to 400 | 67 | 6, 14, 23, 35, 48 |
| 400 to 800 | 139 | 12, 17, 28, 37, 47 |
| 800 to 1600 | 245 | 12, 17, 28, 38, 43 |
| 1600 to 4205 | 184 | 8, 22, 34, 39, 43 |
| all | 657 | 11, 17, 29, 38, 45 |

The spread is the player's: quick where a string is plucked again, slower at the
end of a piece. The median depends on which falls count as stops: with 100 ms
instead of 50 for the 13 dB there are 1067, half within 52 ms, in two groups, around
20 ms and around 55 ms. chiff's 28 ms is a quick stop.

Both of chiff's harps share it. Strings below C3, longer and heavier, are assumed to
stop as fast. Left out: the touch of the hand, and the faint sound that stays in the
recordings some 20 dB down, from the room and the strings still open.

## Where chiff differs

- One string for each key: an emphasis changes all by the same curves, though the
  strengths recorded differ from string to string.
- Keys between the concert harp's recorded ones play the nearest string at their pitch.
- The board is the piano's, not a harp's.
- The noise of finger and string is missing.
