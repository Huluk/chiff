# tune-cello

The cello's recipe: its strings and the resonances of its wood, and how its
playing compares with a cellist's.

Level: **the strings and the wood fitted by this recipe, the playing set by
hand.** `emit --refit` writes `crates/chiff/src/instrument/cello/recorded.rs`
from the recordings. All else, 42 choices from the vibrato to the squeak, stands
in [`inputs.toml`](inputs.toml) with who, when and why. `check` fits again and
fails where chiff differs from the fit or from a choice, or plays farther from
the cellist than its tolerances allow.

A first version: Lars listened to four on 2026-12-27 and found the last good
enough to start with. Its sound is to be gone over again before a release.

## Data

| corpus | what | licence |
|---|---|---|
| `iowa-cello` | scales on each string, mf and ff, one cello in an anechoic chamber (2001): 228 notes | free to use without restrictions |
| `urmp-cello` | the cello's part of three quartets, each recorded alone, and their notes | CC0 |

`iowa-cello` notes the dynamic, the string and the lowest key of a file;
`C4Gb4` on the C string starts at G3, whatever its name. `urmp-cello` notes the
seconds of a part that are compared.

URMP comes as one archive of 12 GB, a `tar.gz`, which `fetch` cannot read. The
six files lie in its first 5 GB, so the download may be stopped there (Ctrl-C);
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

For listening, the three passages as recorded and as chiff plays their notes,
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
- **Wood and strings** (`src/wood.rs`): the level of a harmonic is the loudness
  of its note, a curve by Hz that all notes share (the wood, 48 points an octave,
  held smooth), and what the string gives by harmonic, up to the 16th, and by
  octave from 1 kHz. Least squares, outliers counting less. The harmonics lie
  3.6 dB (RMS) from it.
- **Resonances**: the curve is given the least delay it allows, and 42 resonances
  are fitted to that, within 0.9 dB of the curve: one at each peak below 1.3 kHz,
  above one every seventh of an octave. More would not be measured: a finer curve
  did not predict notes left out any better. What lies between is drawn at random
  (`GRAIN`).
- **Playing** (`src/playing.rs`): on the notes of a passage of 0.45 s and more,
  how far pitch and level move, how far each partial moves by itself, how pulsed
  each band is and what sounds between the partials; the same on chiff playing
  the same notes. The medians, on 2026-12-27:

| | the cellist | chiff |
|---|---|---|
| the pitch swings either way (`sways`) | 11 cents | 15 cents |
| the level moves slowly (`wanders`) | 1.6 dB | 1.2 dB |
| each partial wobbles (`wobbles`) | 1.9 dB | 1.9 dB |
| the level dips as the bow turns (`turns`) | 6.3 dB | 7.4 dB |
| 1.5 to 2.2 kHz beside all below 1 kHz | -20 dB | -22 dB |
| 3 to 4.2 kHz | -40 dB | -46 dB |
| 5.6 to 8 kHz | -47 dB | -51 dB |
| a partial there moves by itself | 4.2 dB | 3.8 dB |

The rest is in `report`. What sounds between the partials includes the room of
the recordings, so chiff lies below it, by 12 dB from 3 to 4.2 kHz.

## Known gaps

- One cello for the strings and the wood, one dataset for the playing.
- `rings`, `attack_ms` and `finger` were read off or set by hand; nothing here
  measures them.
- The squeak was seen in spectrograms and set by eye and ear.
