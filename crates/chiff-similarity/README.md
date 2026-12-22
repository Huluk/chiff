# chiff-similarity

How far chiff's renders are from reference sounds, measure by measure.
Not published; a check for every change of sound.

Each case (`src/cases.rs`: per instrument a few notes across its range,
a chord, a run or a hit where it plays them, and ways of playing them:
a flute kind alone, a pick or a finger, a falling roll, an accent,
offsets, a tongued note, a detached touch, a seed) is rendered at its
rate (a field of the case: 44.1 kHz unless it names another; the
`-48k` suffix of a name is only a naming convention), and measured
(`src/measure.rs`):

- **length** in ms;
- **level**: the RMS over the whole sound, dBFS; **peak**, dBFS;
- **onset**: where the 5 ms RMS first comes within 20 dB of its highest;
- **pitch** at each probe: the power-weighted mean frequency within 60
  cents of the probe's pitch, in a stretch past the attack (each note
  of a run, each pitch of a chord, a click's partial): a steady
  partial's frequency, a vibrato's centre;
- **partial** at each probe: the power within those 60 cents against
  the stretch's, low where the note sounds an octave higher or not at
  all; and **below** it: the most power within 60 cents of an octave
  or a twelfth lower, high where the probe's pitch is only a lower
  note's overtone;
- **centroid**: the spectral centroid, Hz;
- **bands**: the power per octave band (62.5 Hz to 16 kHz) against the
  whole sound's, from Hann frames that overlap by three quarters and
  reach past both ends, so that a click at the very start weighs as
  much as the rest.

The reference files hold these measures per case: `references.tsv`, and
the organ's in `crates/chiff-organ/tests/similarity.tsv` (measured on
renders of its CC BY-SA 4.0 data, so under that licence, as the rest of
that crate's data). Each file's header names the chiff revision and the
command that wrote it.

## Limits

The test (`tests/similarity.rs`) fails only beyond limits that catch a
gross fault (`Limits::default` in `src/compare.rs`): a meant change of
timbre passes, a wrong pitch, silence, clipping or a large jump in
brightness does not.

| Measure | Limit | Why |
|---|---|---|
| pitch, each probe against the reference's | ±3 cents | Tontreffer's bar for its instruments against their targets |
| level | ±3 dB | twice or half the power; a note's loudness is normalised, so more is a fault |
| peak | at most 0 dBFS | above full scale clips |
| partial and below, each probe, where either is above -30 dB | ±6 dB | the note, not its octave or a lower note's overtone |
| onset | ±20 ms, at most a tenth of the reference's length | a start heard as late or early; a 30 ms click within 3 ms |
| length | ±5 ms | notes end at their length, give or take a few samples |
| centroid | ±400 cents | a third of an octave brighter or duller |
| each band, of those within 30 dB of the strongest in the reference or in the render | ±6 dB | a large change of colour in a band that carries the sound, or new energy in a quiet one |

A measure missing in the render (a pitch, an onset, the spectrum of
silence) is a fault too, as are samples that are not finite and probes
or bands unlike the reference's in number. A reference holds every
measure: `--write` refuses a render with one missing, with samples not
finite or that clips, and the file does not parse with a value not
finite.

A probe cannot tell a note from a lower note's overtone at the same
pitch: in `guitar-E-major`, a silent E3 or B3 string passes (the other
four strings fail when silent). In `guitar-Cmaj7` (C3 E3 G3 B3) no
note is an overtone of another.

## The report

```sh
cargo run -p chiff-similarity --release --features organ
```

prints a Markdown table, a row per case: each measure's distance from the
reference, the pitch against the nominal one (for reading; not limited),
whether the samples are the reference's bit for bit (by a hash; on
another platform than the reference's, rarely), and what lies beyond
its limit; it exits 1 if anything does. A filter keeps the cases whose
name contains it (one filter; none matching is an error); `--wav DIR`
writes each render to DIR too, and `--from DIR` measures the WAVs there
instead of rendering. Run it on
every pull request that changes a sound, and paste the table.

`--write NOTE` measures the renders anew and rewrites the reference
files, NOTE going into their header. Only for a change of sound that is
meant, named in its pull request: the references are then the new
sound's, no longer the old one's.

## The references

The first references (2026-12-22) are the measures of chiff's renders at
`012b5b2`'s sound, which matched Tontreffer's Dart synthesis sample by
sample on macOS arm64. They were rendered with `--wav` at the commit
that adds them (its sound still `012b5b2`'s, before any parity shim
was removed) and measured from those renders with `--from`; where a
measure changes, the same renders are measured anew:

```sh
cargo run -p chiff-similarity --release --features organ -- --wav DIR
cargo run -p chiff-similarity --release --features organ -- \
  --from DIR --write "NOTE"
```

The renders (about 10 MB) are not kept here; `--wav` at that commit
writes them again.
