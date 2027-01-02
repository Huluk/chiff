# chiff-tune

Tuning chiff's constants to recordings. A workspace crate, never published;
its API is unstable. It reaches chiff's insides through chiff's cargo
feature `tuning`, off by default and outside semver.

## Data

No data lives in the repository. Each corpus has a manifest,
`tuning/data/<corpus>.tsv` (format in `src/manifest.rs`): source, licence,
credit, and every file with its sha256, size, singer and split.

The cache is `data/` at the repository's root (ignored by git), or
`$CHIFF_TUNE_DATA`:

```sh
cargo run -p chiff-tune -- data where
cargo run -p chiff-tune -- data status <corpus>
cargo run -p chiff-tune -- data fetch <corpus>
cargo run -p chiff-tune -- data adopt <corpus> <folder>   # hard links, checked
cargo run -p chiff-tune -- data scan <folder>             # rows for a manifest
```

Downloads use `curl` over https only; from an archive (zip) only the
files the manifest lists are written, by their listed paths, each once.
From an archive too large to fetch whole a manifest names the bytes of each
file (`#entry=` in its url).
Every file is checked against its sha256 before a stage reads it. Nothing
downloaded is run.

A manifest's licence is free text, for the record; nothing checks it. A
pull request that adds or changes fitted values names the data they were
fitted on and each dataset's licence.

## Splits and people

These rules guard against accidents (a slip in a manifest, a recipe that
uses the wrong rows), not against a manifest or recipe written to get
around them.

- Fits use train rows and rows without a split. Where a corpus's singers
  are people and it has splits, a manifest row of a person without a
  split is refused, so a test singer's extra file cannot reach a fit.
  Checks may also use the validation rows of the people listed as
  `legacy_check_singers` in the recipe's inputs. Reports use validation
  rows. No stage uses test rows.
- Writing a value (`emit`) is refused for validation and test rows, for
  fewer than 3 people where a corpus's singers are people (`speakers
  yes`; corpora of instruments alone are exempt), and where the recipe's
  credits file (`CREDITS.md`) does not link a corpus's source exactly.
- Fits per person stay in the cache's `private/`; `PerPerson::aggregate`
  makes a group value of them from at least 3 people. The types guard
  against a slip only: a recipe can still take one person's value out
  through the public accessors and write it with the group's provenance.

## Measuring

`measure` is Tontreffer's `tool/voice_fit/extract.dart`, ported in its
units and windows: WAV in (mono, halved towards 22.05 kHz), the McLeod
pitch track, harmonic levels and the noise between them, held notes and
their vibrato and attack (WAV only; the Dart also read AIFF, NSP and
ffmpeg input). Its tests run on synthetic signals and chiff's renders;
those on recordings are ignored by default, need VocalSet in the cache
(`tuning/data/vocalset.tsv`) and fail where it is not there:

```sh
cargo test -p chiff-tune --release -- --ignored
```

Deviations from the Dart: notes are measured at the rate the audio was
halved to, where the Dart assumed 22050 Hz. It read 48 kHz files (CSD)
147 cents flat and their times 1.088 times too late; tables of 44.1 kHz
corpora (VocalSet, Cantoría) are comparable.

`measure::held` measures single notes at known pitches, after Tontreffer's
`tool/sound/measure.dart`: the harmonics once built up, the attack and
when each harmonic sets in; from WAV or uncompressed AIFF. `measure::scale`
cuts them from scales, and `measure::emphasis` reads off them what a wind's
partials do from mf to pp and ff.

`measure::release` is not from the Dart: strings let go, how fast each
partial falls and the noise of the mechanism between them, on recordings
and on chiff's own releases.

`measure::plucked` measures notes struck or plucked and left to ring: the
level of each partial at twelve times, its fall in two parts and what
sounds between the partials.

## Recipes

One small binary per instrument under `tuning/<instrument>/`
(`tuning/voice/`, `tuning/cello/`, `tuning/cello-pizzicato/`, `tuning/clarinet/`, `tuning/flute/`, `tuning/harp/`,
`tuning/harpsichord/`, `tuning/harpsichord-stops/`, `tuning/piano/`, `tuning/piano-pedal/`,
`tuning/guitar/`, `tuning/guitar-slurs/`, `tuning/guitar-palm/`) that of the timeline's rooms
(`tuning/rooms/`) and those of the organ's flue stops (`tuning/flues/`), Krummhorn (`tuning/reeds/`) and swell box (`tuning/swell/`) implements `recipe::Recipe` and calls `recipe::main`.
Its stages:

```sh
cargo run -p tune-<x> --release -- fetch | measure | fit | emit --refit | check | report
```

`measure` keeps its results in the cache (`measured/<recipe>/`): as JSON
for the stages after it and, where the recipe gives columns, as a table
(`measured.tsv`, one line per measured item, after its corpus, path,
singer and split). A file a recipe does not need (`Recipe::needs`) may be
missing from the cache.

Its choices (limits, adjustments by ear, fixed values, tolerances, data) are
in `tuning/<x>/inputs.toml`, each with who set it and when.

`tuning/chords/` is fitted to scores, not to recordings: it has stages of its
own and keeps its songs beside it ([its recipe](../../tuning/chords/README.md)).

## What can be reproduced

On 2026-12-25 every recipe (the voice's on 2026-12-26, the harp's and the cello's on 2026-12-27) was run again from the
recordings:
`emit` gave each value of its table (`piano.tsv`, `notes.tsv` and so on) as
committed. These hold what the recordings measure. Only the recipes of the
guitar and the voice (since 2026-12-26), the harp, the cello and the two pianos also fit
chiff's constants from them. What is known of each, and guesses why it differs:

| constants | reproduced | why not, a guess where so marked |
|---|---|---|
| grand, `piano/tables.rs` | nearly: by the median within 0.3 dB and 2 % | its recipe fits them again; the Kawai is measured better now, and chiff has changed since, see [its recipe](../../tuning/piano/README.md) |
| grand's pedal, knock and release | no | set by hand, the knock by ear; the recipe compares them with the recordings |
| grand's half pedal | yes (2027-01-01) | halfway only; the rest of the way is a guess, see [its recipe](../../tuning/piano-pedal/README.md) |
| upright, `piano/upright.rs` | nearly: the levels within 0.3 dB by the median, emphasis within 0.04 dB | its recipe fits the tables again; body and attack were set by hand, the recipe compares them with the recordings, see [its recipe](../../tuning/upright/README.md) |
| guitar, `kinds.rs` | yes, by the median exactly | its recipe fits them again and adjusts them as its inputs say; the archtop's stiffness on two strings and the classical body below 300 Hz differ, see [its recipe](../../tuning/guitar/README.md) |
| guitar's emphasis | within 4 dB, 6 dB at the top of the soft layer | chosen by hand between the median and the farthest notes |
| clarinet's emphasis | yes (2026-12-28) | |
| flute's emphasis | yes (2026-12-31) | half the recorded change of tone from C6 up is chosen by hand, the breath from D6 up by ear, see [its recipe](../../tuning/flute/README.md) |
| guitar let go, `DAMPED` | no: 42 to 14 ms against some 17 to 27 | read off the whole sound, not its partials (guess); see [its recipe](../../tuning/guitar/README.md) |
| guitar's slurs | yes (2026-12-28) | |
| guitar's palm mutes | yes (2026-12-31) | |
| harps' strings | yes, but for the last digits | how long a string slips off the finger and how loud the board is are chosen by hand, see [its recipe](../../tuning/harp/README.md) |
| harps' release | yes, 28.8 ms for 28 | |
| cello's strings and wood | yes | how the bow and the hand move is chosen by hand; the recipe compares it with a cellist, see [its recipe](../../tuning/cello/README.md) |
| cello's plucked strings | yes (2027-01-01) | how long a string slips off the finger, how a chord rolls and how fast a stopped string falls are chosen by hand, see [its recipe](../../tuning/cello-pizzicato/README.md) |
| harpsichord | no | read off the tables and rounded by hand |
| voice: formants, bandwidths, pulse, tilt, spreads | nearly: 37 of 42 formants within 3 %, bandwidths within 21 % | its recipe fits them again; A and the women's U differ, as six of the twenty singers fitted then are held back now, see [its recipe](../../tuning/voice/README.md) |
| voice: classical vowels, waver, high notes, high band | no | fitted in Tontreffer to rendered notes or by scripts not found |
| organ's flue stops, swell box | yes (2026-12-29) | |
| organ's Krummhorn | yes (2026-12-29) | |
| flute but its emphasis, the organ's Trumpet and Oboe, claves, metronome | not tried | no recipe; the flute's compares its harmonics at mf |

## Spectrograms and comparison sheets

Pictures for tuning by eye, written as PNG; nothing is played.

```sh
cargo run -p chiff-tune --release -- spectrogram take.wav -o take.png --f0 track
cargo run -p chiff-tune --release -- compare recording.wav render.wav \
    chiff:female,53:1500 -o sheet.png --tsv bands.tsv --formants 507,1970,2820
```

An input is a WAV file or `chiff:INSTRUMENT[,NOTE …]`, rendered as chiff's
example `render_wav` renders it (48 kHz, 100 ms of silence either side).
Frequency runs from 50 Hz to 12 kHz on a log scale, a line at every C
(`--a4` moves them); the level from 0 dB down 90 dB (`--range`, 1 to
300), 0 dB at each input's loudest bin, or with `--absolute` at a
full-scale sine (the level its bin reads; in the band and difference
panels and the table, its power). The
window is a 46.4 ms Hann, the hop 5 ms (`--window`, `--hop`, in ms).
`--f0 HZ` marks the harmonics of a fixed pitch, `--f0 track` those of the
pitch tracked in each input (`measure`'s track); `--harmonics N` how many
(10), `--formants` marks given frequencies. Levels are drawn in
matplotlib's viridis; `--colours` picks another map (`blue`, `grey`,
`grey-inverted`, `magma`, `inferno`), the marks recoloured to stay
readable on it.

`--mode vowel` draws the vowel view instead: 0 to 4 kHz on a Bark scale
(Traunmüller 1990, with his corrections below 2 and above 20.1 Bark),
ticks at 0.5, 1, 1.5, 2, 3 and 4 kHz (Bark every 5 at the right), the
1.4 to 2.2 kHz band shaded lightly, magma colours over 65 dB, a 42.7 ms
window every 4 ms (1024 samples at 24 kHz, as the vowel spectrograms of
2026-12-09). All panels share one level scale, 0 dB at the 99.7th
percentile of the bins shown of the input where it is highest (as those
spectrograms), so that level differences show; `--absolute` puts it at a
full-scale sine instead. The harmonics of the tracked pitch are dotted
over the spectrogram (`--f0 HZ` dashes those of a fixed pitch, `--f0
none` leaves them out). `--blocks` draws each harmonic k instead as a
block from (k - 0.5) to (k + 0.5) f0 at its level (the power within),
grey where no pitch was found and below half of it, 0 dB at the 99.7th
percentile of the harmonics. Its difference panels and table use bands
one Bark wide (`--bands bark`, also in the pitch view), from the band
holding the pitch (with `--f0 track`, the lowest input's median) or
else from 1 Bark, the last cut at the picture's top (said under it). A
mode's range, window, hop, pitch, bands, colours and 0 dB can be
overridden by their options; its frequency axis (range and scale), ticks
and shading cannot.

`--mode modes` draws the vocal-mode view: 0 to 8 kHz on a linear scale,
a line every kHz, the singer's formant band (2.4 to 3.2 kHz) and the
twang band (2.8 to 4.5 kHz) shaded (twice where they overlap), their
edges labelled at the right; otherwise as the vowel view. Its
difference panels and table use the bands 0-1, 1-2, 2-2.8, 2.8-3.2,
3.2-4.5, 4.5-5 and 5-8 kHz (`--bands modes`), and the table adds three
rows from harmonic levels over voiced frames, as `vocal_modes.py` takes
them: per frame with a tracked pitch, each harmonic's level (its loudest
bin within a quarter of f0), then per frame in dB the twang ratio (the
harmonics from 2.8 to 4.5 kHz over those up to 2 kHz), the alpha ratio
(1 to 5 kHz over below 1 kHz) and the Hammarberg index (the loudest
harmonic below 2 kHz over that from 2 to 5 kHz), averaged over those
frames. Frames without a pitch are left out. What still differs from
the yardstick: the pitch is chiff-tune's track (60 to 1400 Hz), not one
searched near a known note, and the levels are read from the view's
window and rate, not from 64 ms frames at 16 kHz.

`compare` takes the reference first. It stacks a panel per input on the
same axes and scale, then a panel per render of its level minus the
reference's per third-octave band (`--bands octave`) over time, ±20 dB
(`--difference`, 0.2 to 100); there each input's levels are against its
overall level, so the panels show the spectrum's shape, not the gain
(with `--absolute`, against a full-scale sine, so they show the gain too).
It prints the average level per band of each input and each difference
(`--tsv` writes them too). Inputs longer than the shortest are cropped to
it from the start before they are analysed (the pitch track too); inputs
of different rates are each analysed at their own rate with the same
window and hop in seconds, not resampled. Both are said under the picture
and in the printout, as is the start of the labels all inputs share,
which is left out. `spectrogram` refuses `--bands`, `--difference` and
`--tsv`.

## Verify

Checks chiff's own sounds note by note, against nothing but limits:

```sh
cargo run -p chiff-tune --release -- verify            # all, a minute or two
cargo run -p chiff-tune --release -- verify voices
cargo run -p chiff-tune --release -- verify piano male --step 3 --tsv notes.tsv
```

It renders 1.5 s notes at 48 kHz on half the cores, prints a summary per
group and a `FAIL` line per problem, and exits with 1 if there is one.

Checked are the plain tone, piano, harp, harpsichord, guitar, flute and
clarinet from C2 to F6 where they play, the kinds of the last two each
alone too, the harpsichord in each of its preset registrations, and the voices over their whole compass: every vowel in both
sets and humming, the voice types, personas (`--personas`, 8 per type),
takes, blends, and the ends of the compass at A4 = 390, 415 and 480 Hz;
notes held for a minute, the longest chiff
renders (`long`: plain tone, flute, clarinet, voices); also lines: a
melody, and for the voices leaps, their vowels changing. Not checked: the
organ, claves and metronome, chords, plans and timelines.

| Measured | Limit |
|---|---|
| Loudness (loudest 400 ms) | -16 ± 0.5 LUFS; held for a minute, a flute up to 1 LU louder, a voice 2, as the first 1.5 s set the level |
| Peak | -1 dBFS |
| Samples | finite, start and end within 1e-3, DC below -50 dB |
| Pitch without vibrato, first 0.8 s | ≤ 2 % of frames off by over 50 cents, the rest ≤ 3 cents on average |
| Fundamental against the loudest of partials 1 to 8 | ≥ -20 dB |
| From one semitone to the next | brightness ≤ 25 %, fundamental ≤ 8 dB |
| Time | ≤ 12 times the plain tone at C4 (`--limit`), ≤ 45 ms (`--cap`) |

The limits and the measures are those of Tontreffer's `make verify`; on the
instruments both have, they give the same figures. What differs:

- Below C3 the pitch detector listens to frames twice as long, below C2
  four times, as a frame must hold a few periods.
- A voice's pitch counts from 30 ms after it starts to sound: until then
  the detector hears its breath.
- A voice's harmonics cross formants narrow enough to change its
  brightness by up to 52 % in a semitone (a woman's I, F#5 to G5). Where a
  voice goes over a limit from one semitone to the next, it is measured
  every quarter of a semitone, and each of these steps must keep the limit:
  a crossing does, a jump does not.
- A blend's notes are each heard in a room of their own, so neighbours are
  not compared. Their pitch is read from the fundamental alone, from 80 ms
  after they start, as a room can leave one harmonic so much louder that
  the detector takes it for the pitch. The fundamental may be 6 dB weaker,
  as much as a room may take, the pitch 1 cent further off, and among
  others 8 more, sung on purpose.
- A take of a voice may be 2 cents further off: a man's wavering below C2
  does not always even out over the time heard.
- A note held for a minute is listened to from start to end. The flute may
  get 1 LU louder, as its level is set by the note's start.
- How a sound comes through a phone's speaker is printed, not limited.

## Known limits

- A vibrato's depth reads about 0.62 of its true size at 5.5 Hz: the
  pitch track's 93 ms frame averages the swing (`sin x / x`). Depths
  are comparable between recordings and chiff's renders, not with a
  depth asked for.
- chiff's voice reads 11 cents sharp under a 50-cent vibrato (its
  median pitch over the note), to be checked in the voice recipe.

- Files are checked by path, then opened again by path to be used
  (hashed, hard-linked, measured): a process changing the cache in
  between is not noticed. The cache is one person's or one machine's;
  run one command on a corpus at a time.
