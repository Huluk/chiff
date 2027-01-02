# tune-cello-pizzicato

The recipe of the cello plucked: every string, the body that rings with it, how much plucks
differ and what an emphasis changes.

Level: **fitted by this recipe.** `emit --refit` writes
`crates/chiff/src/instrument/cello/plucks.rs` from the recordings and
[`inputs.toml`](inputs.toml), and `check` compares the two again. By hand, each with
who, when and why in `inputs.toml`:

- how weak a fundamental may be, how far a partial may stand out, how high a note may peak, and how far a string is drawn
  to its neighbours (`[limits]`);
- which share of the difference between two plucks is chance (`[limits]`);
- that the recorded cello's wood gives way to that of the bowed cello in chiff, all of it
  (`[limits]`);
- how long a string takes to slip off the fingertip, `SLIPS`, how fast a stopped one
  falls, `STOPPED`, and how a chord is rolled, `GAP`, all in
  `crates/chiff/src/instrument/cello/pizzicato.rs` (`[fixed]`).

## Data

| corpus | what | licence |
|---|---|---|
| `iowa-cello-pizzicato` | scales on each string, pp, mf and ff, one cello in an anechoic chamber (2001): 323 plucks, C2 to B♭5 | free to use without restrictions |
| `iowa-cello` | the same cello bowed, by which its [wood](#wood) is known | free to use without restrictions |

It is the cello, the player and the room of `iowa-cello`, to which the bowed strings are
fitted. The notes of a scale lie 0.8 to 0.9 semitones apart, not one, so the files' names
do not say which is which: `src/plucks.rs` cuts a file where a note starts and finds the
pitch of each.

## Stages

```sh
cargo run -p tune-cello-pizzicato --release -- fetch     # into the cache, 329 MB
cargo run -p tune-cello-pizzicato --release -- measure
cargo run -p tune-cello-pizzicato --release -- fit       # the values against chiff's
cargo run -p tune-cello-pizzicato --release -- check     # the same, within the tolerances
cargo run -p tune-cello-pizzicato --release -- report    # and how far notes start from the recorded ones
cargo run -p tune-cello-pizzicato --release -- emit --refit   # plucks.rs
```

For listening, twelve notes as recorded, as chiff plays them and in turns, at each
strength, their comparison sheet, and any other notes:

```sh
cargo run -p tune-cello-pizzicato --release -- listen out
cargo run -p chiff-tune --release -- compare out/mf-recorded.wav out/mf-chiff.wav -o out/sheet.png
cargo run -p tune-cello-pizzicato --release -- play out.wav 43:1000 43:1000:1 38+45+54:2000
```

The fit hears chiff's own notes to tune and level the strings, so after a change of the
plucked string in chiff, `emit --refit` anew.

## Strings

Each pluck is taken apart into the swings of its partials as [the harp's](../harp/README.md#strings)
are. Of each key the mf plucks are taken on the highest string that has it, drawn half way
to their neighbours on that string. G5 is left out (`left_out`): its octave outlasts its
fundamental, and it was heard an octave high. Then, as chiff plays each:

- a partial that stands out is turned down (`stands_out_db`): from the second up, none
  strikes over 4 dB louder, beside its string, than on the median string within six
  semitones. On C4 and C♯4 the fourth partial did by 10 to 15 dB and was heard as a pling;
- its partials are turned against each other, in steps of a sixth of a turn, until the
  note peaks as little as it can (`less_peaked`): 1 to 4 dB less. How partials stand to
  each other at the start is hardly heard;
- where it still peaks more than 15 dB above its loudness, its quick swings are turned
  down;
- it is tuned and levelled as a harp's.

Held to the harp's 13.8 dB, without turning, the strings lost 5 to 15 dB from 500 Hz to
3 kHz at the start, which is the snap of the finger.

## Body

`src/body.rs` takes the string's swings off a pluck and looks at what is left below
650 Hz in its first 250 ms. Seven resonances, the same Hz and fall for all plucks, explain
58 % of its energy:

| Hz | falls to 1/e in, ms | dB against the string |
|---|---|---|
| 94 | 76 | −19 |
| 190 | 25 | −3 |
| 201 | 39 | −7 |
| 276 | 20 | −17 |
| 348 | 7 | −7 |
| 421 | 30 | −10 |
| 509 | 9 | −12 |

How loud a resonance is does not follow how strongly the string's partials pull there
(no correlation in a comparison made once, outside this recipe), so chiff has them as loud in each pluck.

## Wood

Lars heard the microphone inside the cello, in chiff's plucks and in the recorded ones
alike. It stood 5 feet away, in an anechoic chamber; what sounds close is this cello, as
the bowed recipe [found too](../cello/README.md#method). So `src/wood.rs` fits its wood to
its bowed scales, as that recipe does, and adds to every partial and resonance what the
wood of chiff's bowed cello, a cellist's in a room (URMP), has beyond it. Bowed and
plucked are then one cello. Over thirds of an octave, in dB:

| Hz | 80 | 101 | 127 | 160 | 202 | 254 | 320 | 403 | 508 | 640 | 806 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| added | 4 | 4 | 2 | 9 | 4 | 1 | 5 | 2 | 5 | 1 | −7 |

| Hz | 1016 | 1280 | 1613 | 2032 | 2560 | 3225 | 4064 | 5120 | 6451 | 8127 |
|---|---|---|---|---|---|---|---|---|---|---|
| added | −3 | −8 | −2 | −10 | −6 | −4 | −4 | −4 | 0 | 1 |

A resonance of the body has the mean of the octave around it, as the other cello's lie a
few Hz beside.

Other plucks say the same, compared once, outside this recipe: the cellos of VSCO 2
Community Edition (CC0), a section in a classroom, and another cello Iowa recorded in
2012. Mean levels of 13 notes from C2 to F5 over their first 0.5 s, against all from
100 Hz to 1 kHz, in dB:

| Hz | recorded (2001) | Iowa 2012 | VSCO, loud | VSCO, soft | chiff before | chiff |
|---|---|---|---|---|---|---|
| 800 | −22 | −28 | −23 | −26 | −21 | −27 |
| 1270 | −24 | −38 | −27 | −31 | −22 | −30 |
| 2015 | −25 | −44 | −36 | −40 | −26 | −37 |
| 2540 | −33 | −46 | −37 | −42 | −30 | −40 |
| 4030 | −49 | −55 | −50 | −52 | −52 | −58 |

## Plucks

No key was plucked twice alike. 46 pairs of the same strength and string lie next to the
same key, up to a semitone apart. They differ by 4 to 7 dB in a partial and by 0.49 in the
logarithm of its loss, but part of that is the pitch: the folk harp's plucks of one string
differ by 2 to 5 dB and 0.19. Half is taken for chance (`chance`).

## Emphasis

From one strength to the next, above 400 Hz:

| | pp to mf | mf to ff | at an emphasis of 1 |
|---|---|---|---|
| an octave above the string, dB | 1.2 | 5.2 | 3.2 |
| two octaves and more, dB | 1.5 | 6.9 | 4.2 |
| the body, dB | 0.6 | 1.4 | 1.0 |

chiff takes the mean of both steps, so 1 is a little duller than the ff recorded and −1
duller than the pp. A string slips off sooner at 1, as [on the harp](../harp/README.md#emphasis).

## Chords

No corpus has plucked chords, so how fast one is rolled is chosen by hand (`gap_ms`),
beside two recordings from Freesound, both CC0, looked at once, outside this recipe. From
string to string, in ms:

| recording | gaps |
|---|---|
| [a cello's four open strings](https://freesound.org/s/189957/), one chord | 214, 65, 39 |
| [four chords of a viola](https://freesound.org/s/628821/) | 51; 54, 44; 60, 35; 26, 40 |

Without the first, a string plucked well ahead, they are 46 on average. chiff takes 50 at
seed 0 and 25 to 50 at others.

## How close it comes

The starts of chiff's notes against the recorded ones, these on the same [wood](#wood): the
levels in 24 bands of a third of an octave from 40 Hz up, in the 80 ms from 20 ms before
the onset, as the RMS difference in dB, the median over the keys of a range:

| keys from | 1.5 ms | 3 ms | 6 ms | 10 ms | 15 ms | 25 ms |
|---|---|---|---|---|---|---|
| 36 | 5.0 | 5.2 | 4.8 | 4.5 | 4.3 | 4.1 |
| 43 | 6.5 | 6.5 | 6.6 | 6.6 | 6.2 | 6.3 |
| 50 | 10.1 | 10.3 | 8.9 | 8.3 | 8.3 | 8.1 |
| 57 | 5.7 | 6.1 | 5.7 | 5.6 | 5.7 | 6.5 |
| 69 | 9.1 | 10.0 | 10.6 | 11.0 | 11.7 | 13.2 |

Against the recordings as they are, over the twelve notes that `listen` plays at mf, chiff
is within 3 dB in each third of an octave from 63 to 800 Hz but one, 6 dB stronger at
630 Hz, and 7 to 12 dB weaker from 1 to 2 kHz but 3 stronger at 1.6 kHz: that is the wood
and the partials turned down. At 2.5 kHz it is 21 dB weaker, and up to 13 from there to
6.3 kHz, where it lacks the click of the finger as well.

`chiff-tune verify pizzicato` passes, every note within 4.4 cents, with limits of its own:

- **Softer than others**: up to C5 by at most 1.4 LU, above by up to 5. These fall so
  quickly that a peak of −1 dBFS does not make them as loud.
- **Listened to for 0.2 s** above C5, as the note is gone then. The fit tunes these strings
  over the same time: over 0.8 s it heard nothing and left the top ones 7 to 14 cents flat.

## Where chiff differs

- No fingering: a key always sounds on the highest string that has it.
- How fast a stopped string falls is not from a cello.
- The click of the finger above 2.5 kHz and the room are missing.
