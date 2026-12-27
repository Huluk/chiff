# tune-harp

The harp's recipe: every string of both harps as it was recorded, and how fast
strings fall that a hand stops.

Level: **fitted by this recipe.** `emit --refit` writes
`crates/chiff/src/instrument/harp/strings.rs` from the recordings and
[`inputs.toml`](inputs.toml), and `check` compares the two again. By hand or by
ear, each with who, when and why in `inputs.toml`:

- how weak a fundamental may be (`[limits]`);
- how long a string takes to slip off the fingertip, `SLIPS`, and how loud the
  board rings, `BOARD_DB`, both in `crates/chiff/src/synth/plucked.rs`
  (`[fixed]`).

`STOPPED` in `crates/chiff/src/instrument/harp/mod.rs` is rounded from the fit.
`check` fails where any of these differs from chiff's.

## Data

| corpus | what | licence |
|---|---|---|
| `vcsl-folk-harp` | 29 keys, C2 to G♯6 in whole tones, 2 strengths | CC0 |
| `vcsl-concert-harp` | 45 notes on 23 keys, E1 to F7, up to 3 strengths | CC0 |
| `harpset` | 35 recordings of 13 pieces, with scores; only stopped strings | CC BY 4.0 |

The files of the first two are named an octave below what they sound: `C1` is C2.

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
cargo run -p tune-harp --release -- play out.wav folk 60:1500 48+55+64:3000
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

`src/lib.rs` makes strings of them. Of each key the medium note is taken, else the
softer, else the stronger one. Swings 60 dB below the loudest are left out. The
fundamental is raised to the limit. Quick swings (gone by half within some 50 ms) are
turned down until the note's peak lets it be as loud as others. Then the string is
tuned until chiff's pitch detector hears chiff's note at its pitch, and set to one
loudness.

## Slip

`report` compares the starts of chiff's notes with the recorded ones: the levels in
24 bands of a third of an octave from 40 Hz up, in the 80 ms from 20 ms before the
onset, as the RMS difference in dB, the median over the keys of a range:

| harp | keys from | 3 ms | 6 ms | 10 ms | 12 ms | 15 ms | 25 ms |
|---|---|---|---|---|---|---|---|
| concert | 28 | 8.4 | 7.9 | 8.2 | 7.9 | 7.7 | 7.8 |
| concert | 45 | 4.5 | 3.2 | 3.3 | 3.4 | 3.4 | 3.6 |
| concert | 53 | 4.4 | 4.4 | 3.4 | 3.5 | 4.3 | 6.6 |
| concert | 59 | 6.0 | 4.9 | 5.5 | 5.9 | 7.0 | 8.0 |
| concert | 65 | 4.6 | 6.2 | 8.3 | 8.8 | 9.2 | 11.0 |
| concert | 71 | 16.4 | 17.0 | 17.2 | 17.2 | 17.3 | 17.7 |
| folk | 28 | 4.4 | 4.3 | 5.0 | 5.1 | 5.1 | 5.4 |
| folk | 45 | 5.3 | 3.6 | 3.7 | 4.0 | 4.3 | 5.5 |
| folk | 53 | 5.1 | 4.6 | 4.3 | 4.7 | 5.2 | 6.9 |
| folk | 59 | 4.3 | 2.9 | 3.2 | 3.2 | 3.7 | 5.5 |
| folk | 65 | 4.5 | 6.6 | 8.8 | 9.1 | 9.3 | 9.9 |
| folk | 71 | 9.0 | 9.5 | 10.7 | 10.9 | 10.9 | 11.0 |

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

## Where chiff differs

- One recorded pluck for each string, whatever the accent: chiff has no emphasis on
  the harp, though the strengths recorded would allow one.
- Keys between the recorded ones play the nearest string at their pitch.
- The board is the piano's, not a harp's.
- The noise of finger and string is missing.
