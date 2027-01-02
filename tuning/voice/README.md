# tune-voice

The voice's recipe: chiff's man's and woman's voice tuned to sung recordings,
as Tontreffer's second voice fit did it; what that fit taught is in
[tried and set aside](../../doc/dev/tried.md#voice-the-fit-to-singers).

Level: **fitted here in part.** The recipe fits the formants and their
bandwidths, the folds' pulse, the tilt, the vibrato's rate and how far singers
differ, applies the choices in `inputs.toml` and compares the result with
`crates/chiff/src/instrument/voice/kind.rs`. `fitted.tsv` holds each constant
before and after the choices; into chiff they are copied by hand. The rest is
[not reproduced](#not-reproduced).

## Data

| corpus | licence | splits | measured |
|---|---|---|---|
| `vocalset` (VocalSet 1.2, Wilkins et al. 2018) | CC BY 4.0 | Tontreffer's: 14 train, 3 validation, 3 test singers | arpeggios, scales and long tones (`VOCALSET_TAKES`), 697 files |
| `csd` (Choral Singing Dataset v3, Cuesta et al. 2018) | CC BY 4.0 (from v5 on CC BY-NC) | none | 16 singers, 3 pieces, 48 files |
| `cantoria` (Cantoría 1.0.0, Cuesta, Gómez 2022) | CC BY 4.0 | none | 4 singers, 11 songs in 14 takes (EJB and LBM in two each), 56 files |

Only VocalSet is fitted to, as it alone names its vowels. Manifests in
`tuning/data/`; KUG-VQS (`kug-vqs.tsv`, Public Domain Mark 1.0) has one but
is not measured here. The manifests have no archive yet: adopt a copy
(`cargo run -p chiff-tune -- data adopt <corpus> <folder>`). Files of
VocalSet that are not measured may be missing from it.

## Stages

```sh
cargo run -p tune-voice --release -- measure
cargo run -p tune-voice --release -- check           # chiff against a new fit
cargo run -p tune-voice --release -- emit --refit    # fitted.tsv
cargo run -p tune-voice --release -- report          # singers held back
cargo test -p tune-voice --release -- --ignored      # on the cache's recordings
```

`measure` cuts each file's held notes and measures them
(`chiff_tune::measure::notes`), with labels from the file's name (part,
vowel, take; `src/labels.rs`). Choir notes the detector read an octave
off are measured again at the corrected pitch, as `decide.rb` and
`fix_octaves.dart` did: CSD's by its score (the nearest of the note's
pitch and its octaves to a key of the part's score within 2 s, if within
a semitone), Cantoría's by its pYIN track (dropped where that matches no
octave; the stage's line counts them). The table,
`measured/voice/measured.tsv` in the cache, has one line per note:
corpus, path, singer, split, part, vowel, take, start and length in s,
f0 in Hz, the octave shift in semitones, noise, vibrato rate and depth,
the attack time, phrase start, the attack's slope time, vibrato delay
and the harmonic levels in dB against the loudest (comma-separated).

## Method

- The levels of a note's harmonics are computed, not rendered: chiff's pulse
  and formants (`chiff::tuning::voice`), F1 at least 1.1 times the note.
- All singers of a group are fitted at once, up to 120 notes of each; every
  fifth take of a singer is held back.
- First (`src/first.rs`) all formants up to F5, the bandwidths and the pulse
  are fitted from averages of German long vowels, on straight arpeggios and
  long tones. F3 to F5 and the bandwidths, by the inputs' factor, come from
  here. F6 and F7 were set by hand.
- Then (`src/fit.rs`) F1 and F2 of each vowel, opening and closing are
  searched in turn from the first fit's voice as Tontreffer had it (`MEN`,
  `WOMEN`), held towards it and within the inputs' limits. The men's U and
  pulse come from a second, narrower fit, as they did then.
- The tilt is the best of whole dB.
- How far singers differ: each singer's size, F2, closing and tilt against
  the group's voice, by standard deviation, less what halves of one singer's
  takes differ by. The fits of single singers stay in the cache
  (`private/voice/`).

## What the fit gives back

Against chiff, from the fourteen singers of `train`:

| constants | reproduced |
|---|---|
| F1 to F5 | 37 of 42 within 3 % |
| men's A | no: 770 and 1240 Hz for 710 and 1410; with all eleven men, as then, 690 and 1400 |
| women's A and U | F1 7 and 14 % higher; with all nine women as chiff's |
| bandwidths | within 14 %, F5's 21 %; one each is chosen in the inputs |
| opening, closing | within 0.015 and 0.03 |
| tilt | women's; men's -3 dB for -2, their errors 0.1 dB apart |
| vibrato rate | 5.1 and 5.4 Hz for 5.5; its spread 0.5 and 0.4 Hz for 0.5 |
| spread of formants | women 0.040 for 0.045, men 0.084 for 0.065 |
| spread of F2, closing, tilt | within 0.015, 0.025 and 0.5 dB, but for the women's F2: 0.04, chiff has none |

On Tontreffer's own measurements both fits gave its values back: the first
all of them to its 10 Hz, the second all formants but the men's A within 3 %.

On the three validation singers chiff's voices are as good as the new fit:
11.4 dB by harmonic against 11.1 (men), 10.6 against 10.6 (women).

## Not reproduced

| constants | how they came about, a guess where so marked |
|---|---|
| the factor 0.6 on the bandwidths | from rendered notes against single recordings (`fit.py` to `fit6.py` in Tontreffer's `,yardstick`); the levels of harmonics here change by 0.2 dB at most from 0.6 to 1.3. A choice in the inputs |
| `waver`, the spread of the fundamental, the vibrato's depth | the same scripts, and choices by ear; `measure` reads the depth at 0.62 of its size |
| the men's `middle`, 0.93 | the same scripts, against the contemporary vowels; here, against the second fit's, the median man is at 1.01 |
| `classical` | F1 and F2 along the formant path of Tontreffer's detector, F3 to F5 by LPC, corrected by chiff's voice measured alike; also from KUG-VQS; no script found |
| `high_notes`, `high_band`, `register` | medians of the straight long tones, partly by ear; no script found |
| `breath` | Tontreffer's first fit (guess) |

| the hum | its antiformant follows Fujimura (1962) |
| the onset's approach | VocalSet |
| the glides of a run | Annotated-VocalSet and vocadito |

Chiff's values came from Tontreffer's fits: the man's voice from sung long tones,
arpeggios and scales of eleven men in VocalSet (C3 to F4), the woman's from nine women
(C4 to F5), both fitted again over VocalSet, the Choral Singing Dataset and Cantoría.
The high notes, the bandwidths and how the voice wavers rest on the straight long tones
of seven of each, the vibrato on their scales and arpeggios.

## The end of a line

`inputs.toml` (`fixed.line_*`) says how a sung line dies away. The times are chosen, not
fitted, and compared with the phrases of VocalSet's excerpts, sung straight and with vibrato
by the singers of `train`:

```sh
cargo test -p tune-voice --release -- --ignored --nocapture lines_die_away
```

| After the last time within 3 dB of the level held | 84 phrases, median (middle half) | chiff |
|---|---|---|
| 10 dB down | 110 ms (45 to 180) | 125 ms |
| 20 dB down | 180 ms (100 to 270) | 210 ms |
| 30 dB down | 210 ms (110 to 285) | 255 ms |
| duller by, 3 dB down | 2.4 dB (0.7 to 5.4) | 0.5 dB |
| duller by, 10 dB down | 5.6 dB (3.0 to 8.5) | 0.7 dB |

The test holds chiff's times to the middle half. By this measure, the
slope of the sound against the sound, singers get duller than chiff does; stronger low passes
tried brought it to 1.9 dB at most.

## Types and personas

The steps between voice types and the spread of personas compare singers on like
vowels, so they do not depend on the vowels' targets.

- **The average man** sings the fitted tables 0.93 as high: eight of nine men in
  VocalSet were fitted at 0.77 to 0.93 of them, classically trained singers against
  the contemporary targets. The classical ones lie about 2.5 % lower on average, so
  some of the 0.93 may be theirs, and a man sung with `VowelSet::Classical` may come
  out that much too low.
- **Voice types**: the step from bass to tenor (7 %) and from alto to soprano (3.5 %)
  is rounded from what the sections of the Choral Singing Dataset differ by on like
  vowels and pitches, Cantoría's quartet and singers of VocalSet. The recordings agree
  on the direction, less on the size (bass to tenor 1 to 12 %).
- **Personas**: the spreads are at most those between the singers of VocalSet (the
  fourteen fitted and three more), less the scatter within one. A man's tilt and
  fundamental are narrower, as further off he sounded like none of them. These are few
  singers, so their middle is surer than their ends. In the breath they could not be
  told apart, so personas do not vary it.

Every value is fitted to a group of singers, none to one alone.

## Inputs

`inputs.toml`: the choices by ear (limits of the formants, the tilt's and the
formants' rounding, bandwidths, fundamental shares), the tolerances of
`check`, and `legacy_check_singers`: VocalSet's three validation singers,
whom the second fit included, for the check only, never a fit. No stage reads
its test singers, though the second fit had them too.

## Deviations from the Dart

- Notes are measured at the true sample rate: the Dart read CSD's 48 kHz
  files 147 cents flat and their times 1.088 times too late, so its CSD
  octave decisions compared a flat pitch at a wrong time with the score.
- Singers as named in the manifests (`female2`, not `f2`); the table
  has a header, the manifest's columns first and the octave shift, and
  holds the harmonics in one cell.
- The MIDI reader refuses data cut short or a status it does not read,
  where the Ruby read on.
- The tilt is chosen by the computed levels, where the Dart rendered eight
  notes of each singer.

## Known limits

- Vibrato depth reads about 0.62 of its true size (the pitch track's
  frame averages the swing; see `crates/chiff-tune/README.md`).
- chiff's voice reads 11 cents sharp under a 50-cent vibrato: to check
  when the fit compares renders with recordings.
- The women's tilt lies at the edge of the range searched (-3 dB): the fit
  would have them brighter still.
