# tune-flues

The recipe of the organ's flue stops: the Principal 8′, the Gedackt 8′, the Octave 4′, the Quint 2⅔′, the
Superoctave 2′, the Bourdon 16′ and the Flute 4′. It says how loud the partials of their pipes are, how these start to speak and drift, and how much
wind a pipe has.
`emit --refit` writes `crates/chiff-organ/data/flues.rs`. What chiff does with it:
[the organ](../../doc/dev/instruments/organ.md).

## Data

| Corpus | What | Licence |
|---|---|---|
| `pitea` | [Piteå School of Music organ](https://familjenpalo.se/vpo/download/), sample set of 2025-07-27 by Lars Palo, Graham Goode and Panos Ghekas: eight stops, each pipe from C2 to C7 | CC BY-SA 2.5 SE |
| `vcsl-organ` | [Versilian Community Sample Library](https://github.com/sgossner/VCSL): the pipe organ's quiet stop and the Renaissance organ's 8′ | CC0 |

So the values go into `chiff-organ` alone. `fetch` gets the pipes listed, 80 MB in all of Piteå's
1 GB. Piteå's files are named `.wav` but are WavPack.

| Voice | Measured on |
|---|---|
| Principal 8′, and the Mixture | Piteå's Principal 8′ |
| Gedackt 8′ | Piteå's Gedackt 8′ and Borduna 8′, the two stops of `vcsl-organ` |
| Octave 4′ | Piteå's Oktava 4′ |
| Quint 2⅔′ | Piteå's Kvinta 2 2/3′ |
| Superoctave 2′ | Piteå's Oktava 2′ |
| Bourdon 16′ | Piteå's Borduna 16′ |
| Flute 4′ | Piteå's Koppelflöjt 4′ |

Until 2026-12-29 the Gedackt was pooled with two positives of the Musikinstrumentenmuseum der
Universität Leipzig, and the Octave, the Quint and the Superoctave had the Principal's
voice, whose table came from Tontreffer.

## Stages

```sh
cargo run -p tune-flues --release -- fetch
cargo run -p tune-flues --release -- measure
cargo run -p tune-flues --release -- check
cargo run -p tune-flues --release -- emit --refit
cargo run -p tune-flues --release -- report
cargo run -p tune-flues --release -- listen <folder>
```

`listen` writes four keys of each voice, as recorded in Piteå and as chiff plays them, for
`chiff-tune compare`.

## Method

- **Partials**: the peak of each in the spectrum from 0.5 to 1.7 s after the onset, both
  channels together, in dB against the first. One that does not stand clear of the noise
  counts as -60 dB.
- **Fade of the first partial** (`broad`): the time in which the whole tone rises from 10 to
  90 %. Up the scale it may only get shorter.
- **Fades of the others** (`leads`): the time to half their steady level, as a part of the
  first partial's.
- **Drift**: how far the level of each partial moves while the pipe is held, up to some 7 Hz,
  in dB RMS around a straight line, without what the noise around it does.
- **Wind**: the noise half way between harmonics, summed from one harmonic to the next, in dB
  against the tone; the median of the second to the eighth gap. It is about as loud in each of
  these, whatever the pipe's pitch, and falls beyond: so it is the pipe's own, not the
  room's. chiff has it 3 dB softer (`limits.wind`), as the blower and the room are in it too.
- **Levels** of the Octave, the Quint and the Superoctave: how loud the first partial of each
  pipe is against that of the Principal's on the same key, as the makers of the sample set
  play the two. The median over the keys is the stop's level in `ranks.tsv`, `rank_level_…` in
  `inputs.toml`: to make a whole stop louder or softer, change that. What a key lies off it is
  smoothed as the rows are, then with the keys around it, and at most 5 dB (`limits.levels`), as
  the room is in the recordings too.
- **Rows**: one every six semitones, the median of the pipes up to three semitones off. Of the
  Gedackt's four stops the median too, half way between the middle two.
- **Character**: the partials have a row for every key. On it a pipe stands out from its
  neighbours, less than 6 semitones off, half as far as recorded, as the harp's strings do.
  The Gedackt's pipes stand out as those of Piteå's Gedackt.

## How close it comes

How far partials 2 to 6 of the recorded pipes lie from the voice, in dB, by the median
(`report`). Together: the median of the pipes up to three semitones off.
Level: how loud the stop was recorded against the Principal, in dB.

| Recorded stop | Voice | Each pipe | Pipes together | Together, by the Principal's voice | Level |
|---|---|---|---|---|---|
| pitea:HVPrincipal8 | principal | 1.5 | 1.9 | 1.9 | +0.0 |
| pitea:POSGedakt8 | gedackt | 2.7 | 3.5 | 17.3 | -5.3 |
| pitea:SVBorduna8 | gedackt | 6.5 | 5.0 | 12.5 | -9.6 |
| vcsl-organ:Pipe Organ/Quiet | gedackt | 6.2 | 6.8 | 15.9 | -6.7 |
| vcsl-organ:Renaissance Organ/8' | gedackt | 5.8 | 4.5 | 18.2 | -0.1 |
| pitea:HVOktava4 | octave | 1.3 | 2.1 | 3.9 | -4.9 |
| pitea:POSKvinta223 | quint | 1.3 | 1.6 | 7.4 | -5.5 |
| pitea:HVOktava2 | superoctave | 0.9 | 1.5 | 5.3 | -4.7 |
| pitea:SVBorduna16 | bourdon | 1.5 | 2.2 | 15.9 | -4.7 |
| pitea:POSKoppelflojt4 | flute | 1.6 | 2.4 | 12.0 | -5.8 |

- A voice lies nearer to each pipe of its stop than to the pipes around it together, as it
  has half of each one's character.
- The Gedackt lies between four stops that differ from each other, so it is none of them.
- The Octave, the Quint and the Superoctave drawn over the Principal (`BRIGHT`): how far their sum
  lies from that of the recorded pipes, octave by octave over the key, on the keys C2 to C5.
  Worked out from the tables on 2026-12-29, not part of `report`. Higher up chiff's Superoctave
  breaks back, which no level makes up for.

  | Levels | RMS |
  |---|---|
  | set by ear until 2026-12-29 (−9, −13, −15 dB) | 4.0 dB |
  | the best single one for each stop (−6.9, −6.8, −8.8 dB) | 2.9 dB |
  | along the keys, as here | 2.4 dB |
- Rendered and measured alike, chiff's low notes drift as far as the recorded ones, within
  1 dB for most partials.

## Not fitted here

- The levels of the Principal, the Gedackt and the Mixture were set by ear. The Bourdon's and the
  Flute's are chosen in `inputs.toml`, near the level they were recorded at, the same on every key.
- The reeds and the chiff's puff.
- The colour of the wind: chiff's is plain noise between two edges. Heard next to the real
  pipes it should be louder, but would first have to sound more like theirs.
- The recordings have the sound of their rooms, which also makes a pipe seem to start slower.
