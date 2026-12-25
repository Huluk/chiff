# tune-voice

The voice's recipe: chiff's voice tuned to sung recordings, as
Tontreffer's second voice fit (`tool/voice_fit/`) did it; what that fit
taught is in [tried and set aside](../../doc/tried.md#voice-the-fit-to-singers).

Level: **measure only.** The fit, check, emit and report wait for the
voice's table in `chiff::tuning` (voice port V1); until then they stop
with a note.

## Data

| corpus | licence | splits | measured |
|---|---|---|---|
| `vocalset` (VocalSet 1.2, Wilkins et al. 2018) | CC BY 4.0 | Tontreffer's: 14 train, 3 validation, 3 test singers | arpeggios, scales and long tones (`VOCALSET_TAKES`), 703 files |
| `csd` (Choral Singing Dataset v3, Cuesta et al. 2018) | CC BY 4.0 (from v5 on CC BY-NC) | none | 16 singers, 3 pieces, 48 files |
| `cantoria` (Cantoría 1.0.0, Cuesta, Gómez 2022) | CC BY 4.0 | none | 4 singers, 11 songs in 14 takes (EJB and LBM in two each), 56 files |

Manifests in `tuning/data/`; KUG-VQS (`kug-vqs.tsv`, Public Domain Mark
1.0) has one but is not measured here. The manifests have no archive
yet: adopt a copy (`cargo run -p chiff-tune -- data adopt <corpus>
<folder>`).

## Stages

```sh
cargo run -p tune-voice --release -- measure
cargo test -p tune-voice --release -- --ignored   # on the cache's recordings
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

## Inputs

`inputs.toml`: the second fit's choices by ear (limits of the formants,
the tilt's rounding, men's F3 width and fundamental share, women's F1
width) and `legacy_check_singers`, VocalSet's three test singers, which
the second fit included: for the check only, never a fit.

## Deviations from the Dart

- Notes are measured at the true sample rate: the Dart read CSD's 48 kHz
  files 147 cents flat and their times 1.088 times too late, so its CSD
  octave decisions compared a flat pitch at a wrong time with the score.
- Singers as named in the manifests (`female2`, not `f2`); the table
  has a header, the manifest's columns first and the octave shift, and
  holds the harmonics in one cell.
- The MIDI reader refuses data cut short or a status it does not read,
  where the Ruby read on.

## Known limits

- Vibrato depth reads about 0.62 of its true size (the pitch track's
  frame averages the swing; see `crates/chiff-tune/README.md`).
- chiff's voice reads 11 cents sharp under a 50-cent vibrato: to check
  when the fit compares renders with recordings.
