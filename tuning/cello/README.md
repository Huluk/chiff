# tune-cello

The cello's recipe: its strings and the resonances of its wood, and how its
playing compares with a cellist's.

Level: **the strings and the wood fitted by this recipe, the playing set by
hand.** `emit --refit` writes `crates/chiff/src/instrument/cello/recorded.rs`
from the recordings. All else, 55 choices from the vibrato to the squeak, stands
in [`inputs.toml`](inputs.toml) with who, when and why. `check` fits again and
fails where chiff differs from the fit or from a choice, or plays farther from
the cellist than its tolerances allow.

Lars took the fourth version for a first one on 2026-12-27, and found it pained and
rough beside more recordings the same day. The wood was then fitted to the
cellist's own cello, the starts of notes and the upper partials changed, a short
ring of the body added, the vibrato made uneven and the bow made to scratch as it
turns, each after he had listened.

## Data

| corpus | what | licence |
|---|---|---|
| `iowa-cello` | scales on each string, mf and ff, one cello in an anechoic chamber (2001): 228 notes | free to use without restrictions |
| `urmp-cello` | the cello's part of four pieces, each recorded alone, and their notes | CC0 |

`iowa-cello` notes the dynamic, the string and the lowest key of a file;
`C4Gb4` on the C string starts at G3, whatever its name. `urmp-cello` notes the
seconds of a part whose playing is compared; the wood is fitted to all of it.

URMP comes as one archive of 12 GB, a `tar.gz`, which `fetch` cannot read. The
eight files lie in its first 5 GB, so the download may be stopped there (Ctrl-C);
if it breaks off before, the same command goes on where it was. `tar` stops once
it has the files, and `data adopt` checks them:

```sh
curl -L -C - -O https://zenodo.org/records/5034983/files/Dataset.tar.gz
tar -xzf Dataset.tar.gz --occurrence=1 \
    $(awk -F'\t' '/^[0-9]/ {print "Dataset/" $1}' tuning/data/urmp-cello.tsv)
cargo run -p chiff-tune --release -- data adopt urmp-cello Dataset
```

## Stages

```sh
cargo run -p chiff-tune --release -- data fetch iowa-cello   # into the cache, 142 MB
cargo run -p tune-cello --release -- measure
cargo run -p tune-cello --release -- fit       # the values against chiff's
cargo run -p tune-cello --release -- check     # the same, within the tolerances
cargo run -p tune-cello --release -- report    # chiff beside the cellist
cargo run -p tune-cello --release -- emit --refit   # recorded.rs
```

For listening, the four passages as recorded and as chiff plays their notes,
their comparison sheet, and any other notes:

```sh
cargo run -p tune-cello --release -- listen out
cargo run -p chiff-tune --release -- compare out/AuSep_4_vc_38_Jerusalem-recorded.wav \
    out/AuSep_4_vc_38_Jerusalem-chiff.wav -o out/sheet.png
cargo run -p chiff --release --example bowed -- out/a.wav 1 1 50:1000 ~57:2000
```

## Method

- **Harmonics** (`src/scales.rs`): the middle of each note is read along its own
  turns, by its pitch from moment to moment, so that no waver blurs them; what
  lies between them is taken off.
- **Strings** (`src/wood.rs`, `curve`): the level of a harmonic is the loudness of
  its note, a curve by Hz that all notes share (the wood, 48 points an octave,
  held smooth), and what the string gives by harmonic, up to the 16th, and by
  octave from 1 kHz. Least squares, outliers counting less. The harmonics lie
  3.6 dB (RMS) from it. Only the strings are taken from it, and the wood above
  7 kHz.
- **Wood** (`another`): the same on the notes of URMP of 0.3 s and more, their
  strings given: 4.9 dB. Fitted by a sketch of this to the same pieces, two others
  of URMP (24, 26) lay no farther from it. The wood of the scales' cello, corrected
  by hand, lay some 8 dB off, with humps near 800 Hz and from 1.8 to 2.8 kHz.
- **Resonances**: the curve is given the least delay it allows, and 35 resonances
  are fitted to that, within 1.1 dB of the curve: one at each peak below 1.3 kHz,
  above one every seventh of an octave. Weaker ones drawn at random ring on
  after them (`FINE`), chosen by ear.
- **Playing** (`src/playing.rs`): on the notes of a passage of 0.45 s and more,
  how far pitch and level move, how far each partial moves by itself, how pulsed
  each band is and what sounds between the partials; the same on chiff playing
  the same notes. The medians, on 2026-12-27:

| | the cellist | chiff |
|---|---|---|
| the pitch swings either way (`sways`) | 11 cents | 11 cents |
| a swing takes longer or shorter than the next (`pace`) | 4 % | 8 % |
| and is wider or narrower (`width`) | 20 % | 26 % |
| the level moves slowly (`wanders`) | 1.6 dB | 1.1 dB |
| and trembles (`trembles`) | 0.3 dB | 0.3 dB |
| each partial wobbles (`wobbles`) | 1.8 dB | 1.7 dB |
| the level dips as the bow turns (`turns`) | 6.3 dB | 7.3 dB |
| and falls between notes 50 to 250 ms apart, 300 Hz to 1 kHz (`between_notes`) | 8.3 dB | 9.0 dB |
| and from 1 to 4 kHz | 5.1 dB | 8.4 dB |
| the bow scratches as it turns, 400 Hz to 1 kHz (`scratch`) | -16 dB | -19 dB |
| 1 to 2 kHz | -21 dB | -26 dB |
| 2 to 5 kHz | -41 dB | -49 dB |
| 1.5 to 2.2 kHz beside all below 1 kHz | -20 dB | -22 dB |
| 3 to 4.2 kHz | -40 dB | -43 dB |
| 5.6 to 8 kHz | -47 dB | -50 dB |
| a partial there moves by itself | 4.2 dB | 2.8 dB |

These passages have more wide, steady swings than whole pieces, over which the
cellist's are as uneven as chiff's. The rest is in `report`. What sounds between
the partials includes the room of the recordings, so chiff lies below it, by 15 dB
from 3 to 4.2 kHz.

## Known gaps

- One cello for the strings, another for the wood, one cellist for the playing.
- Every note is as loud as another, where the cellist shapes phrases.
- `rings`, `attack_ms` and `finger` were read off or set by hand; nothing here
  measures them.
- The squeak was seen in spectrograms and set by eye and ear.
