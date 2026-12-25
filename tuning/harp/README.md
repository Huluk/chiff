# tune-harp

The harp's recipe: `HarpKind::Folk` tuned to recordings of a folk harp, and how
the strings of both harps fall when plucked and when stopped. The strings and the
body of the concert harp were fitted in Tontreffer and have no recipe.

Level: **fitted by this recipe, then smoothed, rounded and partly chosen by hand.**
`emit --refit` writes `fitted.tsv`: each constant as the recordings give it and,
where another was chosen, that one too. What was chosen and why is in
[`inputs.toml`](inputs.toml) under `[fixed]`, how far smoothing and rounding may go
under `[tolerance]`. `check` compares chiff's constants with both, and chiff's own
notes, measured as the recordings are, with the recordings' medians. Nothing is
written into chiff.

The constants were first fitted with throwaway scripts; this recipe repeats what
they did. chiff keeps the constants it had, as the new fit is no closer to the
recordings: half of all partials lie within 5.5 dB of it, within 5.3 dB of chiff's.

Two constants are not fitted here: how long the string takes to slip off the
fingertip (`RELEASES`) and `scatter`, both compared by hand.

## Data

| corpus | what | licence |
|---|---|---|
| `vcsl-folk-harp` | 29 keys, C2 to G♯6 in whole tones, 2 strengths | CC0 |
| `vcsl-concert-harp` | 45 notes; only their first fall | CC0 |
| `harpset` | 35 recordings of 13 pieces, with scores; only stopped strings | CC BY 4.0 |

The files of the first two are named an octave below what they sound: `C1` is C2.
The two microphones of the folk harp are apart from each other, so their powers are
averaged.

## Stages

```sh
cargo run -p tune-harp --release -- fetch     # into the cache, 270 MB
cargo run -p tune-harp --release -- measure
cargo run -p tune-harp --release -- fit       # the constants against chiff's
cargo run -p tune-harp --release -- check     # the same, within the tolerances
cargo run -p tune-harp --release -- emit --refit   # fitted.tsv
```

For listening, and for a table of chiff's own partials:

```sh
cargo run -p tune-harp --release -- play out.wav folk 60:1500 48+55+64:3000
cargo run -p tune-harp --release -- chiff folk
```

## First fall

How much quicker the fundamentals of both harps fall at first (`DROPS` in
`folk.rs`, `concert.rs` and `crates/chiff/src/synth/plucked.rs`) is fitted by
`src/first_fall.rs`: the level of each fundamental at 14 times from 32 to 512 ms
after the pluck, less that of chiff's note without its first fall, both harps at
once, as they share the time it takes. On the folk harp it gives 1.4 dB from G3 up,
where chiff has 2.5: that was set by hand, between the two harps.

Whole notes were compared once, with a script that is not kept: the level of a note
over 12 ms windows, from 60 Hz up, less that of chiff's note, both from 20 to 40 ms
after the pluck on, medians in dB, before and with chiff's first fall:

| harp, keys | 80 ms | 125 ms | 200 ms | 320 ms |
|---|---|---|---|---|
| folk, C4 to B4 | −1.6, −0.7 | −2.2, −1.1 | −2.3, −1.0 | −1.9, −0.5 |
| folk, C5 to B5 | −1.5, −0.7 | −1.9, −0.9 | −2.3, −0.7 | −4.8, −3.3 |
| concert, C4 to B4 | −4.4, −3.2 | −5.5, −3.3 | −5.7, −3.3 | −5.1, −2.6 |
| concert, C5 to B5 | −1.6, 0.1 | −1.4, 0.9 | −1.2, 1.6 | −1.5, 1.8 |

Single notes scatter by some 3 dB around that, as their partials beat, and the
stronger notes fall more than the softer ones.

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

## Method

- `chiff_tune::measure::plucked` takes each note's partials. Their levels 0.06,
  0.17, 0.5 and 1.2 s after the pluck are explained at once by strike point,
  fingertip, losses and body (`src/strings.rs`), robustly, with one gain per note
  and both strengths counting alike; partials below the noise count as "at most".
- The decay of the fundamentals is their loss over the first 15 dB, as they fall
  fast at first and slower later; the median of neighbouring strings, like the
  inharmonicity.
- Several fits lie within 1 % of each other and trade the losses of the upper
  partials, the fingertip and the body's low end against each other. The best of four
  starts is taken; such constants have wide tolerances.
- Body: a hill around 250 Hz takes away most of what the strings leave between
  130 and 400 Hz, some 5 to 9 dB.
- Knock (`src/knock.rs`): what sounds between the partials, its resonances read off
  the notes from F♯4 up. 14 of those found below 1.1 kHz are in chiff, picked by
  hand, the two lowest turned down. Its level is the one at which chiff's own notes,
  measured alike, are as loud between their partials as the recorded ones.
- The brightness above 4 kHz in the bass was set by hand to the notes' bands.

## How close it comes

Compared once, with a script that is not kept.

Mean error of partials 1 to 16, 60 ms after the pluck, each note levelled first,
on the notes it was fitted to; the two strengths of one string differ by 8 dB.

| chiff's | levels, softer | louder | losses, softer | louder |
|---|---|---|---|---|
| folk harp | 6.9 dB | 5.9 dB | 0.53 octaves | 0.48 octaves |
| concert harp | 8.6 dB | 7.0 dB | 0.66 octaves | 0.63 octaves |

## Where chiff differs

- One harp only: its single strings' quirks are smoothed away, but its body is
  this harp's.
- The fundamentals below C3 are some 10 dB stronger than recorded, so that low
  notes are heard at their pitch.
- Fundamentals fall evenly; recorded, they slow down after the first third of a
  second or so.
- The noise of finger and string above 5 kHz at the pluck is missing.
- No emphasis: chiff has none on the harp, though the two strengths would allow a
  fit.
