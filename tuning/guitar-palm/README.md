# tune-guitar-palm

The recipe of the guitar's palm mutes: how much faster a string's partials fall
under the palm of the plucking hand, and how much softer they start.

Level: **fitted**. `check` compares the fit with `USUAL` and `FIRM` in
`crates/chiff/src/instrument/guitar/palm.rs`, which are set from `palm.tsv`.

## Data

| corpus | used for | licence |
|---|---|---|
| AG-PT-set, Stefani and Turchet, 2023 | palm mutes and open plucks over the soundhole, mezzo-forte: 6 players on 7 steel-string guitars, all strings, open to between the 15th and 20th fret, each three times | CC BY 4.0 |

- 83 recordings, 4971 notes. The palm mutes of one guitar's sixth string are
  missing from the dataset.
- Recorded by pickup. Every level is taken against the open pluck of the same
  key, string and guitar, so that matters little.
- Nylon strings and archtops: no recordings, so they are muted as these are.
- The archive is far too large to fetch whole. The manifest names the bytes of
  each file in it; together that is about 0.7 GB.
- Zenodo may refuse so many downloads in a row (error 429). Then download the
  files at a slower pace by any other means and `chiff-tune data adopt` them.

## Stages

```sh
cargo run -p tune-guitar-palm --release -- fetch     # into the cache
cargo run -p tune-guitar-palm --release -- measure   # a quarter of a minute on 4 cores
cargo run -p tune-guitar-palm --release -- check
cargo run -p tune-guitar-palm --release -- emit --refit   # palm.tsv
cargo run -p tune-guitar-palm --release -- report    # chiff's own palm mutes
cargo run -p tune-guitar-palm --release -- listen FOLDER   # WAV files
```

`listen` writes the same notes as recorded, as chiff plays them, and one after
the other; the first two are for `chiff-tune compare`.

## Method

1. The dataset's labels say when each note starts and which it is.
2. Follow each partial in steps of 5 ms, down to 25 dB below its start or 8 dB
   above what sounds beside it. A line through its levels gives how it starts
   and how fast it falls.
3. Set each partial muted against the same one open, the middle of the takes of
   each: how much faster it falls, and how much softer it starts.
4. The recordings differ in gain. Partials below 500 Hz are taken to start alike,
   as they hardly swing beside the bridge.
5. Per player, the median in each octave. `usual` is the middle of the seven
   guitars, `firm` the mean of the two muted the most. A tone above 0 dB counts
   as 0.

## What the players do

How much faster partials fall, per s, by octave around:

| player | 200 Hz | 400 | 800 | 1600 | 3200 | 6400 |
|---|---|---|---|---|---|---|
| LucFra | 0.8 | 1.4 | 4.4 | 9.8 | 24.1 | 46.1 |
| MicRos | 1.0 | 3.5 | 12.5 | 36.9 | 65.2 | 95.2 |
| DavRos | 2.0 | 9.0 | 25.2 | 43.3 | 53.8 | 45.8 |
| LucTur | 4.3 | 11.0 | 34.0 | 58.1 | 72.1 | 91.9 |
| DomSte | 5.4 | 17.2 | 39.7 | 68.3 | 66.2 | 53.0 |
| GiaFer | 8.1 | 35.9 | 61.1 | 61.0 | 65.4 | 58.2 |
| LucTur2 | 20.8 | 68.8 | 88.0 | 116.9 | 127.9 | 142.4 |
| chiff, 25 % | 2.5 | 5.6 | 16.0 | 26.0 | 34.2 | 36.1 |
| chiff, 50 % | 4.8 | 10.5 | 30.9 | 49.9 | 66.7 | 68.9 |
| chiff, 75 % | 8.4 | 22.5 | 43.4 | 60.4 | 81.5 | 87.0 |
| chiff, 100 % | 15.7 | 42.4 | 61.6 | 74.6 | 99.0 | 110.9 |

They differ more than tenfold at 400 Hz, which is why chiff's palm has a
firmness and not only on and off.

How much softer partials start, in dB:

| | 200 Hz | 400 | 800 | 1600 | 3200 | 6400 |
|---|---|---|---|---|---|---|
| LucFra | 0.0 | −0.1 | −1.3 | −3.3 | −6.0 | −9.4 |
| MicRos | −1.0 | 1.0 | −0.9 | −2.3 | −9.4 | −21.2 |
| DavRos | −0.6 | 0.5 | 0.9 | −1.7 | −4.9 | −11.3 |
| LucTur | −0.5 | 0.1 | 0.1 | −3.2 | −8.9 | −12.8 |
| DomSte | −0.5 | 0.0 | −3.6 | −10.2 | −15.8 | −21.5 |
| GiaFer | −0.6 | 0.4 | −6.4 | −8.7 | −9.5 | −13.9 |
| LucTur2 | 0.0 | 0.5 | −9.4 | −17.9 | −19.8 | −23.8 |
| chiff, 25 % | 0.0 | −0.1 | −1.6 | −2.6 | −3.6 | −4.3 |
| chiff, 50 % | 0.2 | −0.3 | −2.4 | −4.8 | −8.0 | −9.6 |
| chiff, 75 % | 0.1 | −0.6 | −6.1 | −9.6 | −10.5 | −11.9 |
| chiff, 100 % | 0.2 | −1.5 | −10.4 | −14.3 | −13.2 | −14.4 |

`measure` prints the players' rows, `report` chiff's. The octave around 100 Hz
is told by the recordings of three guitars only.

## Where chiff differs

- **The click of the pick is lost under the palm.** In the first 46 ms four of the
  players' muted notes on the low strings hold 4 to 12 dB less above 2.8 kHz
  than their open ones, chiff's 13 to 15 dB less: some of what is heard there
  lies between the partials, and the palm does not dull that. This noise is
  not modelled. (Looked at once by hand, not by the recipe.)
- At 50 % its partials from 6400 Hz up start 4 dB brighter than the fit asks,
  read against its open notes.
- On the comparison sheet chiff is up to 20 dB duller above 1.2 kHz. Most of
  that is not the palm: its open notes are as much duller than theirs, which
  are taken by pickup, not by microphone.
- `LucTur` and `LucTur2` are one player on two guitars.
