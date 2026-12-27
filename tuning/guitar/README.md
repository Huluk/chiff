# tune-guitar

The guitar's recipe: chiff's archtop, flat-top and classical guitar tuned to
recordings.

Level: **fitted here, then adjusted as `inputs.toml` says.** The recipe fits
the constants in `crates/chiff/src/instrument/guitar/kinds.rs` and the
emphasis in `strings.rs` to the recordings, applies the inputs' choices and
compares the result with chiff. It also measures chiff's own notes as it does
the recordings' and compares the two. `fitted.tsv` holds all of it, each
constant before and after the choices; into chiff they are copied by hand.

## Data

| corpus | used for | licence |
|---|---|---|
| `meta-steel-guitar` | flat-top; emphasis | CC0 |
| `shinyguitar` | archtop; how strings are let go | CC0 |
| `meta-nylon-guitar` | classical | CC0 |
| `iowa-guitar` | classical: losses, body | free, no restrictions |

Read off by hand, without a manifest: the lowest resonances of 63 classical
guitars, from taps on them (Robert Mores' archive, CC BY 4.0), the timing of the
pick's strums (GuitarSet, CC BY 4.0, 974 strokes by six players; chords by
NoiseCollector, Freesound, CC BY 3.0). See `CREDITS.md`.

## Stages

```sh
cargo run -p tune-guitar --release -- fetch     # into the cache
cargo run -p tune-guitar --release -- measure
cargo run -p tune-guitar --release -- check     # chiff against the recordings
cargo run -p tune-guitar --release -- emit --refit   # fitted.tsv
```

For listening, and for a table of chiff's own partials:

```sh
cargo run -p tune-guitar --release -- play out.wav arch_top 52:1500 \
    40+47+52+55+59+64:3000:0.5:7 52:800/2000
cargo run -p tune-guitar --release -- chiff flat_top pick 0
```

A stroke is `keys:ms[:emphasis[:seed[:up]]]`; `800/2000` lets go after
800 of 2000 ms.

## Method

- `chiff_tune::measure::plucked` takes each note's partials: level at twelve
  times, and a fall in two parts.
- Levels are explained as pluck place, string and body together, robustly,
  with one gain per note; partials below the noise count as "at most". Of a
  few places of the pluck the one with the least error is taken.
- The body is then taken apart into four or five resonances and a smooth
  curve, the best of the fits from many starts.
- Losses are one curve over frequency per string, rising by 3 % a fret.
- Shinyguitar's second string was not played: it lies between its neighbours.
- The classical guitar's strings are toned as Meta's; losses and body lie
  between Meta's and Iowa's.
- By hand (`adjust` and `fixed` in `inputs.toml`): the strings differ less
  than fitted, and the body's lowest resonances are less prominent, so that
  neighbouring notes stay alike (`chiff-tune verify guitar`). The losses are 10
  to 19 % less than fitted, as chiff's notes, measured, fell so much faster.

## What the fit gives back

The recipe replaces the scripts the constants were made with. By the median
it gives their values again exactly. What differs:

| constants | chiff against the recipe | why |
|---|---|---|
| archtop, stiffness of strings 3 and 6 | 41 % more, 20 % less | read off by hand |
| classical, radiation below 300 Hz | up to 3 dB less | the recipe finds a closer fit; its first resonance is 3 dB weaker for it |
| emphasis | up to 4 dB either way, 6 dB in the soft layer at 6.5 kHz | chosen by hand between the median and the farthest notes; the soft layer is lost in the noise |

By hand, without a fit: the strings' levels in a strum, and how a finger and a
pick differ (`Touch`).

## How close it comes

Mean error on notes held back from the fit of strings and body, each note
levelled first; the bodies' lowest resonances and the emphasis were set
with all notes in sight. "Before" is chiff's guitar of revision 1.

| kind | levels, before | now | losses, before | now |
|---|---|---|---|---|
| flat-top | 9.3 dB | 7.5 dB | 0.96 octaves | 0.62 octaves |
| archtop | 17.2 dB | 11.0 dB | 1.05 octaves | 0.69 octaves |
| classical | 8.6 dB | 7.5 dB | 1.29 octaves | 0.49 octaves |

## Where chiff differs

- The archtop's fundamentals below 140 Hz are far stronger than recorded:
  without them low notes are heard an octave high.
- The archtop is some 10 dB duller than recorded from 700 Hz up on its low
  notes, 10 to 18 dB from 1.4 kHz up on its high ones. The fundamentals kept
  are not the reason: against the partials from 140 to 500 Hz it is as dull.
- Emphasis 1 and −1 go as far as the brighter half of the steel-string
  guitar's loud layer and the duller half of its soft one, against its middle
  one; they are taken over for nylon.
- The attack (`MISSING`, `EARLY`) is set by hand to the first 40 ms of
  Meta's notes, steel picked at three strengths, nylon with a finger and two
  picks, in bands from 0.3 to 12 kHz. The archtop has the same: that of
  its recording sounds distorted. Steel with a finger is nylon's difference
  between finger and pick; no recording of it was at hand.
- The thumb's strum is a guess by ear: no recording labelled as a strum with the
  fingers was at hand.
- Let go, chiff's strings fall to 1/e in 42 ms on the lowest to 14 ms on the
  highest (`DAMPED` in `strings.rs`). Shinyguitar's 85 releases, partial by partial
  (`fall_ms`), do not reproduce that: some 17 ms from 3 to 13 dB down, 27 on
  the highest; down to 18 dB, 22 to 27 and 34. A guess why: the script the
  curve was read from printed the level of the whole sound. That falls by its
  first 10 dB in some 33 and 41 ms on the low strings, 24 in the middle and 13 at
  the top, the hand's noise and the body included, which chiff adds on its own.

The choices by ear and by hand, to be kept by a refit, are in
`inputs.toml` under `adjust` and `fixed`, the tolerances below them. A fixed
value whose name holds no constant (`hand_level_db` and so on) only records
what chiff holds.
