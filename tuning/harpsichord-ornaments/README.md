# tune-harpsichord-ornaments

The recipe of how often a harpsichordist (`OrnamentStyle::Harpsichord`) plays which
ornament where ([how they are chosen](../../doc/dev/arranging.md#ornaments)). It writes
`crates/chiff/src/arrange/harpsichord_tables.rs`.

Level: **everything in the table is fitted to signs composers wrote**. How each
ornament is played is after books and stands in `crates/chiff/src/plan/ornaments.rs`; what is
by judgement is [listed below](#by-judgement).

## Data

The highest voice of 17 pieces and the bass of two, as typeset for the Mutopia Project:

| Pieces | Typeset by | Licence |
|---|---|---|
| F. Couperin, *L'art de toucher le clavecin* (1716): the allemande and all eight preludes; the bass of the allemande and of the sixth prelude | Nicolas Sceaux | CC BY 2.5 |
| J.-Ph. Rameau, *Les tendres plaintes*, *Tambourin* (1724), *Les sauvages* (1728) | Ludovic Sardain | public domain |
| J. S. Bach, French Suite 5, BWV 816 (1722): allemande, sarabande, gavotte, bourrée, loure | Joel Mayes | public domain |

`melodies.txt` has their notes and signs, in the notation of the scores, with the address
of each and the SHA-256 of its file. The fit needs nothing else. No recording is fitted to.

Left out: the courante and the gigue of the suite, which run in quick notes and have one
sign between them; the Goldberg aria, the French Suites 3 and 6 and the Partita 4, which
are CC BY-SA; C. P. E. Bach's rondo H. 288, which is for the fortepiano.

## Stages

```sh
cargo run -p tune-harpsichord-ornaments --release -- count           # the signs of each piece
cargo run -p tune-harpsichord-ornaments --release -- check           # chiff has these numbers
cargo run -p tune-harpsichord-ornaments --release -- emit --refit    # harpsichord_tables.rs
```

`check` wants the table as fitted, without a difference, as its numbers are rounded to
hundredths. It also has chiff ornament the plain tunes and compares: each kind may come a
tenth less or more often than written, or one time, which is what the fit leaves. The
test `ships_what_it_fits` is the same.

## What the scores have

Of 951 notes that stand out, on a beat and 300 ms long or more, 154 have a trill, 57 a
small note before them (some with a mordent after it) and 35 a mordent; one has a turn.
Couperin writes a sign on 44 in 100, Rameau and Bach on 19 in 100.

| A note | Notes | With a sign |
|---|---|---|
| after a shorter one | 553 | 32 % |
| after one as long or longer | 398 | 17 % |
| in a slow piece | 324 | 36 % |
| in a quicker one | 627 | 21 % |
| before the last of a phrase, as chiff hears it | 48 | 40 %, a trill on 33 % |

By the way the tune comes to it, written and as chiff plays the same tunes:

| | The same note | A step up | A step down | A third down | Further up | Further down |
|---|---|---|---|---|---|---|
| Couperin, trills | 6 | 1 | 27 | 12 | 1 | 3 |
| chiff at 1 | 11 | 3 | 24 | 8 | 3 | 2 |
| Couperin, small notes | 0 | 31 | 3 | 8 | 1 | 2 |
| chiff at 1 | 0 | 32 | 5 | 8 | 0 | 0 |
| Couperin, mordents | 0 | 16 | 1 | 0 | 8 | 0 |
| chiff at 1 | 1 | 18 | 0 | 0 | 5 | 1 |
| Rameau and Bach, trills | 21 | 13 | 35 | 19 | 13 | 3 |
| chiff at 0.5 | 17 | 14 | 41 | 18 | 12 | 6 |
| Rameau and Bach, small notes | 0 | 2 | 1 | 6 | 0 | 3 |
| chiff at 0.5 | 0 | 4 | 1 | 6 | 0 | 0 |
| Rameau and Bach, mordents | 0 | 0 | 1 | 0 | 6 | 2 |
| chiff at 0.5 | 1 | 2 | 0 | 0 | 5 | 1 |

So the composers bear out C. P. E. Bach's rule that mordents belong to rising notes and
trills to falling ones, and hardly write the turns his book has.

## Method

1. `src/fit.rs` takes the odds of a trill, a small note and a mordent against a plain note
   as a product: of the ways from the note before and to the next, of a shorter note
   before, of a slow piece, of the end of a phrase, of a sign on the note before, and of
   others of the kind in the last seconds. What Couperin has more is fitted beside it, by
   the way from the note before (logistic regression by Newton's method).
2. The odds are held to one as by a normal distribution, as firmly as finds the signs of
   each piece best from those of all others: `count` shows this. The mean surprise a note is
   then 0.61, against 0.75 where the odds are the same on every note.
3. `src/play.rs` has chiff ornament the plain tunes with twelve seeds. The odds of each kind
   are moved until it comes as often as written, since chiff looks for the best of the whole
   tune and leaves out what does not fit. An amount of 0.5 is set by Rameau and Bach, 1 by
   Couperin, 0.25 is half of 0.5.
4. The bass has the shares counted in Couperin's two: a mordent on 39 % of the notes it leaps up
   to, a trill on 23 % of those it steps down to.

## By judgement

- What stands out (300 ms) and what is slow (a beat of 750 ms) are as for the style after
  Quantz.
- The tempi. Those of Couperin's pieces, the sarabande and two of Rameau's are the
  typesetters'; five were set for this recipe, as `melodies.txt` says.
- A small note is played only where its chord is heard and the note belongs to it, and only on
  steps and thirds down; no trill on the first note of a tune. Turns are left out.
- The three composers stand for all: they wrote signs for nearly all they wanted
  (Couperin) or left more to the player (Bach).
