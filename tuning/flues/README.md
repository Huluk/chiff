# tune-flues

The recipe of the organ's flue stops: the Gedackt 8′, the Octave 4′, the Quint 2⅔′, the
Superoctave 2′, the Bourdon 16′ and the Flute 4′. It says how loud the partials of their pipes are and how these start to speak.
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
| Gedackt 8′ | Piteå's Gedackt 8′ and Borduna 8′, the two stops of `vcsl-organ` |
| Octave 4′ | Piteå's Oktava 4′ |
| Quint 2⅔′ | Piteå's Kvinta 2 2/3′ |
| Superoctave 2′ | Piteå's Oktava 2′ |
| Bourdon 16′ | Piteå's Borduna 16′ |
| Flute 4′ | Piteå's Koppelflöjt 4′ |

Until 2026-12-29 the Gedackt was pooled with two positives of the Musikinstrumentenmuseum der
Universität Leipzig, and the other three had the Principal's voice.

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
- **Rows**: one every six semitones, the median of the pipes up to three semitones off. Of the
  Gedackt's four stops the median too, half way between the middle two.

The Principal's table comes from Tontreffer. Measured in this way, its recordings give its
partials again (first row below), so the voices are of one kind.

## How close it comes

How far partials 2 to 6 of the recorded pipes lie from the voice, in dB, by the median
(`report`). Together: the median of the pipes up to three semitones off.
Level: how loud the stop was recorded against the Principal, in dB.

| Recorded stop | Voice | Each pipe | Pipes together | Together, by the Principal's voice | Level |
|---|---|---|---|---|---|
| pitea:HVPrincipal8 | principal | 3.2 | 1.2 | 1.2 | +0.0 |
| pitea:POSGedakt8 | gedackt | 4.8 | 2.2 | 18.5 | -5.3 |
| pitea:SVBorduna8 | gedackt | 5.5 | 4.1 | 13.3 | -9.6 |
| vcsl-organ:Pipe Organ/Quiet | gedackt | 6.8 | 5.3 | 15.4 | -6.7 |
| vcsl-organ:Renaissance Organ/8' | gedackt | 6.3 | 4.1 | 19.4 | -0.1 |
| pitea:HVOktava4 | octave | 3.2 | 0.8 | 3.7 | -4.9 |
| pitea:POSKvinta223 | quint | 2.6 | 0.7 | 8.2 | -5.5 |
| pitea:HVOktava2 | superoctave | 2.4 | 0.6 | 5.4 | -4.7 |
| pitea:SVBorduna16 | bourdon | 3.3 | 0.9 | 16.5 | -4.7 |
| pitea:POSKoppelflojt4 | flute | 3.7 | 0.8 | 13.0 | -5.8 |

- The voices of one stop each are as close to their recordings as the Principal is to its own.
- The Gedackt lies between four stops that differ from each other, so it is none of them.
- Single pipes differ from their neighbours by some 3 dB. chiff evens that out.

## Not fitted here

- The levels of the ranks against each other were set by ear. The Bourdon's and the Flute's
  are chosen in `inputs.toml`, near the level they were recorded at.
- The Principal, the reeds and the chiff's puff.
- The recordings have the sound of their rooms, which also makes a pipe seem to start slower.
