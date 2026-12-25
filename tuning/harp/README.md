# tune-harp

The harp's recipe: `HarpKind::Folk` tuned to recordings of a folk harp. The
concert harp was fitted in Tontreffer and has no recipe.

Level: **fitted with throwaway scripts, then smoothed and rounded by hand.**
The constants in `crates/chiff/src/instrument/harp/folk.rs` come from the notes
this recipe measures; it measures chiff's own notes in the same way and compares
the two. It writes nothing into chiff.

## Data

| corpus | keys, strengths | licence |
|---|---|---|
| `vcsl-folk-harp` | 29, C2 to G♯6 in whole tones, 2 | CC0 |

Its files are named an octave below what they sound: `C1` is C2. Its two
microphones are apart from each other, so their powers are averaged.

## Stages

```sh
cargo run -p tune-harp --release -- fetch     # into the cache, 80 MB
cargo run -p tune-harp --release -- measure
cargo run -p tune-harp --release -- check     # chiff against the recordings
cargo run -p tune-harp --release -- emit --refit   # folk.tsv
```

For listening, and for a table of chiff's own partials:

```sh
cargo run -p tune-harp --release -- play out.wav folk 60:1500 48+55+64:3000
cargo run -p tune-harp --release -- chiff folk
```

## First fall

How much quicker the fundamentals of both harps fall at first (`DROPS` in
`folk.rs`, `concert.rs` and `crates/chiff/src/synth/plucked.rs`) was fitted with
throwaway scripts, not by this recipe, on `vcsl-folk-harp` and on the concert harp
of the same library (CC0): 58 and 32 notes from C2 to G♯6. The level of a note over
12 ms windows, from 60 Hz up, less that of chiff's note, both from 20 to 40 ms
after the pluck on, medians in dB, before and with the first fall:

| harp, keys | 80 ms | 125 ms | 200 ms | 320 ms |
|---|---|---|---|---|
| folk, C4 to B4 | −1.6, −0.7 | −2.2, −1.1 | −2.3, −1.0 | −1.9, −0.5 |
| folk, C5 to B5 | −1.5, −0.7 | −1.9, −0.9 | −2.3, −0.7 | −4.8, −3.3 |
| concert, C4 to B4 | −4.4, −3.2 | −5.5, −3.3 | −5.7, −3.3 | −5.1, −2.6 |
| concert, C5 to B5 | −1.6, 0.1 | −1.4, 0.9 | −1.2, 1.6 | −1.5, 1.8 |

Single notes scatter by some 3 dB around that, as their partials beat, and the
stronger notes fall more than the softer ones.

## Release

How fast a stopped string falls (`STOPPED` in `crates/chiff/src/instrument/harp/mod.rs`)
was measured with a throwaway script, not by this recipe, on the 35 recordings
of [HARPSET](https://doi.org/10.5281/zenodo.18282225) (CC BY 4.0), one harp:

- partials 1 to 8 of each pitch in the score, A4 at 442 Hz, each through a 30 ms
  Hann window;
- a stop is a fall of at least 15 dB from a steady level (within 5 dB over the
  80 ms before) that stays down for 60 ms; a partial two pitches share counts once;
- its time to 1/e comes from the time between 3 and 15 dB down, corrected for what
  the window adds.

| Hz | partials | time to 1/e, ms: 10, 25, 50, 75, 90 % |
|---|---|---|
| 131 to 200 | 22 | 9, 12, 27, 43, 68 |
| 200 to 400 | 66 | 7, 14, 22, 35, 49 |
| 400 to 800 | 139 | 12, 17, 28, 38, 47 |
| 800 to 1600 | 245 | 12, 17, 28, 38, 44 |
| 1600 to 4205 | 184 | 9, 22, 34, 39, 43 |
| all | 656 | 11, 17, 29, 38, 45 |

The spread is the player's: quick where a string is plucked again, slower at the
end of a piece.

## Method

- `chiff_tune::measure::plucked` takes each note's partials. Their levels 0.06,
  0.17, 0.5 and 1.2 s after the pluck are explained at once by strike point,
  fingertip, losses and body, robustly, with one gain per note and both
  strengths counting alike; partials below the noise count as "at most".
- The decay of the partials is then set to their loss over the first 15 dB, as
  the fundamentals fall fast at first and slower later.
- Body: a hill around 250 Hz takes away most of what the strings leave between
  130 and 400 Hz, some 5 to 9 dB.
- Knock: what sounds between the partials from 140 Hz to 1.1 kHz, its
  resonances read off the notes from F♯4 up, its level and fall compared on
  chiff's own notes.
- Brightness above 4 kHz in the bass is set by hand to the notes' bands.

## How close it comes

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
