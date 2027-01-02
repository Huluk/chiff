# How arranging works

What the steps of [arranging](../arranging.md) do in detail, what they are fitted to
and how good they are. How to use them is on that page. The code is
`crates/chiff/src/arrange/` and `crates/chiff/src/improvise/`.

## Hands

`split_hands` searches the most comfortable way to play the notes. Chord by chord (notes
within 30 ms) the lowest go to the lower hand and the others to the upper; a
hand pays for each jump, less the longer it had for it, for stretching over
about an octave, notes it still holds included, for notes on the other side
of B3, for playing while it holds a note, and for idling. The amounts are
fitted to piano parts of the OpenScore Lieder Corpus (CC0; see
[credits](../../CREDITS.md)), taking the staff a note is written on for its
hand. In 495 songs by 42 composers it was not fitted to, 91 % of the notes
go to their staff, against 84 % for a split at middle C. It errs most where
the hands share a register, as with broken chords above middle C close under
the melody.

A chord event with notes for the lower hand becomes its notes, as a chord
event is all of the upper hand; a note's place in the events, which errors
name, moves with it. A track comes back as it is in another style, where a
note is already of the lower hand, and where no two notes sound together.

## Left hand

Each chord lasts from its start to the next one's and changes on a beat: a beat
plays the one that sounds longest in it, the earlier of equals. One that ends
before the first chord gets no notes. A figure starts anew with each chord, each
bar, and each half of a bar of four beats or of 6/8. The key is read by
`MovingBass` alone. It is one for the whole track: where a song changes key,
pass the part in each key as a track of its own, with its bars; each then ends
on a held chord.

A kind of chord has up to four notes: root, third, fifth and a sixth or a
seventh. `Broken` and `BassAndChords` play the sixth or seventh in place of the
octave, a hymn always has it, and `Held`, a triad struck at once, leaves it out.

**Figures**, among the common ones of the left hands in the songs of the
OpenScore Lieder Corpus: `Broken`, root, fifth, octave (or seventh) and tenth
and back, a note for each part of a beat, ringing on until the chord changes, as
under a pedal; `BassAndChords`, the root on the first beat and the chord on the
others; `Held`, a triad struck at once. `Hymn`, `MovingBass`, `OpenFifths` and
the three open ones, `OpenChords`, `Rising` and `StrongAndWeak`, are described
below. The last chord is always held. The lowest roots lie from D2
to C♯3, those of held triads from G2 to F♯3; a note less than a minor third
under the melody is left out. These choices are by judgement.

The instruments play the figures in their own ways, by judgement too: on the organ,
whose notes do not fade, a broken chord does not ring on and the bass of
`BassAndChords` lasts one beat; the harp rolls its chords, 28 ms from one note to the
next, and the harpsichord, 18 ms.

**Hymns.** `Hymn` spreads each chord over a bass, a tenor and an alto, each led
to the next by small steps. An organist plays the bass with the feet, so the
three may lie more than a hand apart. Each voice pays for each semitone it
moves, and the voices for lying low, high or far apart, for a chord without its
fifth or not over its root, and for parallel fifths and octaves; the cheapest
way through the piece is played. The costs are fitted to 172 hymns of the [Open
Hymnal Project](../../CREDITS.md) (public domain). In 110
others, given the chord, the soprano and the voices before, it picks the same
three notes as the hymn in 50 of 100 chords, of 16 ways on average; taking the
nearest notes over the root would in 13. As many chords as in the hymns, 7 of
10, are over their roots, the first and the last nearly always. On the organ a
tenor or an alto that stays is held on, up to a minute. The voices sound alike,
each 8 dB under the melody, but not under an organ's
[moving voice](#a-voice-in-the-right-hand).

**Moving bass.** `MovingBass` is one line, as the left hand plays in 83 to 99 of
100 places in nine harpsichord pieces looked at: a note a beat, two on the last
beat of a bar and before the last chord, in a compound metre one for each
division. The likeliest line is searched: how likely a note is depends on its
place in the chord, the key and the register, and on how the line comes to it,
by step or leap, onward or back. The amounts are fitted to 23 of 52 harpsichord
pieces of the [Mutopia Project](../../CREDITS.md) (CC0, no
fugues). In the other 29, given the chord and the line before, the likeliest key
is the composer's in 36 of 100 notes, of 32 keys; the nearest root in 24. Two
amounts, for going back and for stepping on, are set lower than fitted, as the
likeliest line of all otherwise steps twice as often as the pieces do. It rests
where the melody goes too low for it.

**Open fifths.** `OpenFifths` plays the root, the fifth and the octave one after
another and leaves the third out, the last chord included; a diminished chord
has its third instead of a fifth. The notes rise at the start of a chord, an
eighth apart, in a bar of three beats a beat apart; then a fifth or an octave
follows on each beat left. Both halves of a bar are one where the chord stays.
All ring on until the chord changes. The roots lie from D2 to C♯3, an octave
lower only where that stays on the folk harp's strings, from C2 on. Folk
harpists call the figure 1-5-8, and harp guides name it as the most common
accompaniment. It suits the instrument and its tunes: without a third it goes
with a tune in any mode, and nearly every fifth lies on strings tuned to one
key, so no lever is moved. No openly licensed folk harp arrangements were found
to fit it to: the figure and its rhythm are by judgement. In the 13 harp pieces
and studies of [HARPSET](https://doi.org/10.5281/zenodo.18282225) (Lucía Mena
García, 2026, CC BY 4.0), looked at but not fitted to, the left hand never
strikes two notes at once, and in 73 of the 91 bars it plays in it starts on its
lowest note.

**Open chords.** Three figures that leave room for the tune, made for harps:

- `OpenChords` strikes a chord where it changes and lets it ring: root, fifth and
  tenth, one after another, 60 ms apart. One that stays for more than four
  seconds is struck again with a bar. Where the tune holds a note, a figure rises
  through the chord to the tune's next note: root, second, third, fifth, octave
  and on, an eighth apart. It does so under notes of three quarters or more, from
  a quarter after them, and under a half note that ends a phrase, from an eighth
  after it.
- `Rising` plays close triads in the octave under the tune instead, and the figure
  from the start of the note held, in place of a chord.
- `StrongAndWeak` gives each bar, or each half of one of four beats, a strong
  beat and a weak one: the root, with fifth, octave and tenth rolled over it,
  35 ms apart, then fifth and octave together, softer, on the last beat.

In all three the bass falls on the beat and the others follow it, the root lies
from C2 to B2 where it is spread, and no third, second or tritone over the bass
lies below C3. The second is left out where it is not in the key. Against the
tune the bass of `StrongAndWeak` is at −5 dB, its chord at −7 and the weak one at
−9; the chords of the others are at −6 and the figure that rises at −7. An
instrument that sustains strikes each chord at once. `StrongAndWeak`, the bass on
the beat and the clear low register follow the advice of the harpist [Andrew
Lawrence-King](../../CREDITS.md) for early harps; the rest is by judgement, and all
numbers are set by ear.

## A guitar alone

`fingerstyle` (`fingerstyle.rs`) writes the accompaniment under a guitar's tune. It is no
`Figure` of a left hand: thumb and fingers of one hand pluck both tune and accompaniment,
and it takes both hands to play any of it. All of it is by
judgement; no openly licensed fingerstyle arrangements were looked for to fit it to.

**What a hand can hold.** Each note, those of the tune too, has a string and a fret. The
hand lies at one of 16 places on the neck and reaches four frets from there, to the 19th.
Open strings sound at any place. A note of the tune lies on the highest free string in
reach. A grip has at most four fingers, the first of which may lie across several strings
if no open one is under it, counted with each note of the tune.

**Which grip.** Each beat has one, and the cheapest way through all of them is played, as
the [strums](#strums) choose theirs. In hundredths:

| It costs | |
|---|---|
| no root in the bass | 800 |
| no third, no sixth or seventh, in the tune neither | 300, 150 |
| each string for the broken chord missing of two; a third one | 200; −30 |
| no second bass | 70 |
| a note too high for the lowest of the tune over it | 100 |
| each fret up the neck, each finger, each semitone of the bass over E3 | 25, 25, 20 |
| from one beat to the next, each fret of the way | 40 |
| each string that changes while the chord stays | 100 |
| a beat without a grip | 2500 |

A note of the tune held into the next beat keeps its string; where it could not, the hand
rests. Under C3 a note lies at least a fifth over the bass.

**What is plucked.** The bass on the first beat of a chord and every other beat after it,
in 6/8 and the like on each, in 3/4 on the first alone, in turn with a second one where
the grip has it. On the eighths between, the inner strings one after another, up and back,
where the tune strikes nothing; on the beats alone where eighths come quicker than 150 ms.
The bass is 6 dB under the tune, the others 9 dB. The last chord is rolled, 45 ms from
string to string.

**One note to a string.** The planner ends a note only where its key is struck again. So
the hand's notes are written as long as they can ring: to the next note on their string,
of the tune too, to where the hand leaves the fret, or to where the tune comes within a
minor third of them.

## Chords for a tune

- **Which chords**: in major and minor all major and minor triads and three
  diminished ones, those outside the key seldom; a dominant, also of another
  chord, has its seventh where that is sung. In Dorian and Mixolydian six triads
  of the mode.
- **Where they change**: at the bar line, and at the half bar in 4/4, 2/2, 6/8
  and other bars with two halves of a dotted quarter note or more. An upbeat of
  at most half a bar has none.
- **How they are found**: each bar or half has the chord that is likeliest
  there, all others considered (a conditional random field): by how long each
  note sounds in it, its last note, those just before and just after it, by the
  chord before and the one after, and by how often the mode has each chord,
  first, last and anywhere. How well a note goes with a chord depends on its
  steps above the root and, in major and minor, on its degree of the scale, how
  well one chord follows another on the steps between their roots. Phrases are
  not looked at.
- **Chant** has no bars. After the accompaniments of the Solesmes tradition its
  chords are few and change only where a neume starts, rather between phrases;
  the other notes pass. In minor the chords of the raised seventh are left out.

The tables are fitted to 542 songs of the OpenScore Lieder Corpus and 206 folk
tunes and older popular songs with chord symbols (all CC0; see
[credits](../../CREDITS.md)) by [their recipe](../../tuning/chords/README.md). In 112
other folk tunes, given the melody and the key, the chord is the one written in
70 % of the bars or halves in which something is sung, in 253 Lieder by other
composers in 51 % (always the tonic: 30 %). Much of the rest is taste, as many
chords go with a melody: 82 % of the time sung in the folk tunes is on a note of
the chord found, 79 % on one of the chord written.

How often Dorian and Mixolydian have each chord and how one follows another is
set by hand, as too few songs in them were at hand to fit to; so is all of chant.
Those weights come from Tontreffer's harmoniser; those of Mixolydian, and what a
change costs in a chant, are by ear.

`downbeat` takes the beat or half of one within the first bar that puts long notes and
the ends of phrases on the strongest places, 0 if none is better than the start.

## Chords for a track

`track_chords` reads the melody as a `Tune` and gives it to `chords`: the track's lead, or
the highest notes where it has none, each until the next, at the nearest 24th of
a quarter note in its bar. So notes held into the next, chords under the melody
and a lower hand change nothing. A track says nothing of changes of metre,
caesuras or chant: with the score at hand, `chords` knows more. It takes any
instrument, also one that has no left hand.

`track_key` goes by how long each note of the melody sounds in all and by the last
one. It is fitted to the same songs, and right in 229 of the 253 other Lieder and 104
of the 112 other folk tunes, of which 5 are Dorian or Mixolydian; where it is wrong,
mostly a key with nearly the same notes.

`key` does the same for a `Tune`, by the lengths of its notes alone, so that neither the
bars nor an upbeat matter. Four rules beside the tables stand by hand; 6 songs in
Dorian are too few to fit to:

- A minor key found is **Dorian** where the major sixth is sung, at least 1.5 times as
  long as the minor one, and the minor seventh at least as long as the major one. The
  second part keeps out minor tunes that pass the major sixth on the way to the leading
  note.
- A **signature** leaves three keys, the major, the minor and, by the rule above, the
  Dorian one; the likeliest is taken, Dorian by the table of minor with its sixths
  changed over.
- A signature **of 0** is passed over where the key guessed without it holds over 1 %
  more of the time sung, as many files say C major that know no key. Any other was
  written by someone, and is believed.
- Of **fewer than six notes** the first is rather the tonic: a key on it gains 3 for one
  note, evenly less up to none for six. The tables, fitted to whole songs, take a single C
  for the fifth of F minor. One note again and again counts as one.

How often they are right is in the [recipe](../../tuning/chords/README.md#the-key-of-a-tune).
`track_key` has none of these rules: the ornaments of a harp go by it, and would change.

## Voicings

`voicings` places chords by Tontreffer's rules for its `blockChords`, so that its songs
sound the same through chiff:

- the bass on the root, from MIDI 40 to 51; above it every note of the chord in close
  position, the lowest from 52 to 63;
- the inversion with the smallest sum, over its notes, of the semitones to the nearest
  upper note of the chord before; the earlier inversion of equals; the first chord
  against MIDI 58.

A seventh chord may so have a second at the bottom, as F major seventh on 52 53 57 60;
that is as in the app. `Figure::Held` is no substitute: it plays triads in root position,
under a melody in bars, and rolls them on the harp and the harpsichord.

## Strums

`strums` and `grip` come from Tontreffer's guitar (`strum.dart`), with the same strokes and
grips. All of it is by judgement and by ear, nothing is fitted.

- **Grips**: 32 open ones, and the shapes of the E, the A and the D string moved along
  the neck, up to the 8th, 8th and 7th fret (the added ninth on the D string to the 9th).
  They stand over the root. A shape that needs four fingers beside the barre
  is left out. The flat fifths on the E string are the jazz grip with two strings not struck.
- **Kinds beyond Tontreffer's** (suspended, augmented, diminished seventh, ninths) and the
  minor sixth on the A string are the usual shapes of guitar books, from general knowledge.
- **Over another bass** (`over_bass`) no shapes are listed: all grips of four or more strings
  next to each other are tried that hold the chord within four frets and four fingers, a
  fifth left out if need be, then the root, then the ninth. The six best are kept, liked as
  below, less 0.05 for each finger and 0.03 for each fret held. So D/F♯ comes out as 2-0-0-2-3-2.
- **Which grip**: the best way through all chords. A grip gains 2 for being open and 0.15 for
  each string, and loses 0.35 for each fret up the neck and 0.3 for each fret of the way from
  the one before.
- **Strokes** of `Folk`: the [table](../arranging.md#strokes-of-folk). A weak stroke down strikes the four highest
  strings, one up the three highest, 1.3 to 4.7 dB under one on a bar line; a new chord is 0.7
  dB under it in the middle of a bar and 1.4 dB on a beat or off it. The numbers are
  Tontreffer's factors rounded to 0.1 dB.
- **A style is a table**, a `Pattern` in `strum_styles.rs`: strokes for a bar of 4/4, 2/4, 3/4
  or 6/8, where it has its own, the same in every bar or in turn; for all other metres the
  stroke on a bar line, those on the beats and those between; and what strikes a new chord.
  The rules in `strums.rs` know no style by name. To add one:
  1. In `strum_styles.rs` the variant of `StrumStyle`, its `Pattern` and its line in
     `StrumStyle::pattern`.
  2. Its name in JSON: `StrumStyleJson` and the `From` below it in `chiff-json`, the grammar
     in [json.md](json.md), the doc comment of `arrangeStrums` in `dart/lib/src/arrange.dart`.
  3. In `STYLES` of the tests in `strums.rs`, which plays it in many metres, chords and
     tunings; a test of its own for a bar; and in `STYLES` of `examples/strums.rs`, to listen.
  4. A line in both tables of [Styles](../arranging.md#styles) and its sources here.
  5. `CHIFF_WRITE_INTERFACE=1 cargo test -p chiff-check --test interface`.
- **Styles** (`strum_styles.rs`) follow what guitar lessons describe; their levels are by
  judgement. Read on 2027-01-01, mostly as search excerpts, as the pages were out of reach:
  - `Folk` is the pattern Tontreffer had. In 4/4 it is the "down, down, up, up, down, up" of
    [beginners' lessons](https://blog.truefire.com/guitar-lessons/strumming-patterns-2-up-up-up-down-down/).
    In 6/8 it goes down, up, down, up, leaving out the second and fifth eighth. Lessons differ
    there, from [six down](http://www.davejonesguitar.co.uk/pdf/6-8StrumPatterns.pdf) to
    [down, down, up](https://demiurg.app/exercises/six-eight-strumming-pattern/) twice, and
    agree on the stress on 1 and 4.
  - `Jig` is down, up, down on every three eighths, as jigs are
    [taught](https://aodancoyne.com/how-to-accompany-irish-music-traditional-jig-strumming/), and
    [slip jigs](https://www.pegheadnation.com/string-school/courses/irish-backup-guitar/rhythm-patterns-slip-jigs-part-1/)
    too. Tried as `Folk` in 6/8, it was too much for a slow song: Lars, by ear, 2027-01-01, on
    Greensleeves at 56 dotted quarters a minute. So it is a style of its own.
  - `Calm` is the plain stroke on each beat that lessons begin with. No source was found that
    ties it to slow songs.
  - `BassAndStrum`: root and fifth in turn on 1 and 3, the chord on 2 and 4
    ([boom-chuck](https://acousticguitar.com/how-to-boomchuck/)); in 3/4 the bass alternates
    [from bar to bar](https://store.acousticguitar.com/blogs/news/41572929-use-the-alternating-bass-technique-in-3-4-time)
    while the chord stays. In 6/8 and other bars it is by judgement.
  - 3/8 is a waltz too, as in *Santa Lucia*, so every style plays it as 3/4 in notes half as
    long. Before, each eighth was a beat of its own, with a bass on it. Reported from
    Tontreffer, 2027-01-01.
  - `Rock`: muted eighths, all down, the palm lifted
    [on 2 and 4](https://rhythmguitar.org/palm-muting-technique). In GuitarSet's 180
    accompaniments (CC BY 4.0, looked at, not fitted to) rock is struck most often there as
    well, its eighths mostly down. An accent on every third eighth, 3+3+2, is
    [as well known](https://www.premierguitar.com/lessons/rock/master-heavy-metal-rhythms).
    Muted are the three lowest strings, at `PalmMute::USUAL`.
  - `BossaNova`: the fingers on 1, the *and* of 2 and 4, then on 2 and the *and* of 3
    ([one of several lessons](https://guitarsocialclub.com/en/bossa-nova-guitar-rhythm/)), the
    thumb on 1 and 3. A simpler pattern of one bar has the chord on 1, 2 and the *and* of 3.
    The thumb takes the fifth only below the root, else the root again, as
    [lessons](https://www.scribd.com/doc/236592873/Bossa-Nova) say where no fifth is at hand.
    Not done: a chord that comes an eighth before the bar line. Which bar is which counts from
    the tune's first bar line, not from where the guitar starts. GuitarSet's bossa novas were not
    compared.
  - `Habanera`: the bass of the dance, a dotted eighth, a sixteenth and two eighths in 2/4,
    often written [twice as long](https://www.melodigging.com/genre/habanera) in 4/4, on a guitar
    or a piano under light chords. It came with the Cuban
    [contradanza](https://en.wikipedia.org/wiki/Contradanza), in print since *La Pimienta* of
    1836. The chord on the second beat is from the
    [milonga](https://www.adamtully.com/single-post/2017/04/27/intro-to-accompaniment-rhythm),
    a later relative, whose guitar has chords on both beats and the bass of the habanera
    between them. By judgement: root and fifth in turn, the first beat left to the bass alone,
    and the levels, the sixteenth the softest. No lesson was found that says which notes the
    thumb takes. *La Paloma* goes at about 66 quarters a minute.
- **A string alone** (`alone` in `strums.rs`): a [chord is as loud as one note](../concepts.md#loudness),
  so each string of a grip of five is 7 dB under it. A bass string at the level of the chord
  was struck 7 dB harder than in it, and stuck out to Lars by ear in the habanera,
  2027-01-01. Now it is 3 dB over its share, by judgement, as the thumb leads: 4 dB under a
  grip of five strings, 4.8 dB under one of six. Strokes of three and more strings keep the
  levels of their style. Left as it is: the rule for chords itself, by which a chord of any
  size sits as well beside a melody, on every instrument.
- **The fifth in the bass** (`Grip::fifth`) is the one below the root, on the same fret of the
  next lower string, where the grip leaves that out; else that within the grip.
- **Not varied**: each bar is as the one before, though in GuitarSet only 1 to 10 % are.
- **Left out**: swing, whose strokes are stopped after about 0.3 s, and funk.
- **How strongly**: a softer stroke gets an emphasis of 0.04 less for each dB, −0.2 for the
  softest, so that it is duller too, by 2 to 5 dB from 1 to 4 kHz against 100 to 500 Hz. By
  ear. The emphasis of a [performance](#expression), 0.1 for each dB, would dull it by 9 dB.
  GuitarSet was looked at as a check, not fitted to: over 1597 strokes of four strings or more
  a softer one is duller by roughly 0.5 to 1 dB for each dB, between wide limits, as its level
  and its tone are only loosely tied.
- **How long**: a stroke lasts until the last of its strings stops, struck again by a later
  one, or with all of them at the next chord. That is seldom longer than a bar, as a bar line
  strikes the whole grip. Lasting to the next chord would say the same, but a chord held for
  over a minute would then be refused as too long. Tontreffer ends each stroke at the next.
  A muted stroke ends the open ones before it, as the palm comes down on all strings.
- **Two strings** in other tunings: a fifth counts as clean up to 10 cents from pure, so
  that of quarter-comma meantone (5.4) is and the narrow one of just intonation (21.5) is not.
  Over a bass with neither fifth nor third above it, as in C/G, it is a clean fourth or a sixth.
- **Chant** is sung in free rhythm, and Tontreffer's strokes in 4/4 went against it: in
  *Dies irae* 168 of 518 fell between the notes. Chords are to be few there: H. Potiron's
  *Treatise on the Accompaniment of Gregorian Chant* calls one on each rhythmic group
  excessive, and has a chord last by the weight of the place it marks. That is for the organ,
  which holds a chord; a guitar's dies away. Struck at its changes alone, a chord of
  *Dies irae* would last up to 56 s at 75 quarter notes a minute; struck again where a phrase
  starts, 5.6 s, with 91 strokes instead of 518. No source was found that says how to strum
  chant: the phrase starts are by judgement.

In 9/8 and 12/8 the stroke up comes on the third eighth of a beat, as in 6/8. Tontreffer had
it half a beat after the one down, between two eighths.

## Right hand

The melody stays as it is, the highest note and the loudest: the added ones are 9
dB softer or more, as under any [lead](../tracks.md#harmony). They last as long as
its notes and lie 2 to 12 semitones under them, none below G3. `amount` is how
many, from 0, none, to 1, two under nearly every note. At a half it is about as
many as in the songs below.

How many notes and which are fitted to 20 783 notes in 675 songs of the
OpenScore Lieder Corpus (CC0; see [credits](../../CREDITS.md)),
those where the piano's right hand plays the singer's melody: a third stand
alone, four in ten have one note under them and the others two or more. They
have more on bars and beats, on long notes and on repeated ones, and stay with a
number for a while. Which notes go best is searched for the whole tune: notes of
the chord and of the key, thirds and sixths first, that move little or along
with the melody, without a row of fifths. In songs by composers it was not
fitted to, given the chord and the notes before, the likeliest single note is
the composer's in 52 of 100, where the nearest note of the chord is in 44; of
two notes both are in 53, the nearest in 42. The amounts are then fitted to all
songs. How much the place of a note and the number before it weigh is set by
hand, as the likeliest numbers of all otherwise hardly ever change.

### A voice in the right hand

- `SecondVoice`: a third or a sixth under each note, as in a duet; what
  `RightFigure::usual` gives for the organ and the harp. The piano
  has none: there it is `RightFigure::Fuller`.
- `MovingVoice`: runs on under the notes of the melody with a motif that returns, as
  the altos in the chorale preludes of Bach's Orgelbüchlein: up to four notes to a
  slow beat, two to a quick one, and it rests on the last note.
- `Suspensions`: a second voice that is held over into the next chord or note where
  that makes it a dissonance, and goes a step down to a consonance while the melody
  waits. It keeps to the rules in G. H. Stölzel's Kurzer und gründlicher Unterricht
  (about 1719 to 1749; Derek Remeš, Music Theory Online 26.3, 2020): against the
  bass the ninth goes to the octave and the fourth to the third, under the tune the
  second to the third, on the beat, with a consonance before; but the seventh of a
  dominant may be held over, too. How many there are depends on the chords and the
  tune: often one in four to eight beats, in some lines none.
- `LuteStyle`: usual on the harpsichord, whose strings die away. Where the melody
  holds, notes of the chord are struck after it one at a time and evenly, a quarter
  to half a second apart, three to twelve semitones under it, and held down, two at
  most, also into the next chord where it has them; where nothing would ring on, one
  is struck with the melody. Where the melody is quick, nothing is added between its
  notes. The last chord is broken once and rings. F. Couperin ends
  L'Art de toucher le clavecin (1716) by preferring "broken chords well under the
  hand, things in Lute style and syncopations" to long-sustained notes, and
  Frescobaldi (1615) has chords broken so that the instrument is not left empty
  (both after A. Dolmetsch, The Interpretation of the Music of the XVII and XVIII
  Centuries, 1915); C. P. E. Bach's Versuch, too, has slow notes filled out for that
  reason.

None goes below G3, and the best line is searched for the whole tune. The hymn of
the left hand stays clear of a note that is held over: the bass has the root, and
the tenor and the alto leave out the note it goes to.

The voice is 4 dB softer than the melody, but as loud on the harpsichord, where one
hand on one manual has no softer touch. On the organ a moving voice is as loud, and
a hymn under it, too, its bass 3.5 dB louder, so that all voices sing alike as on one
manual; play both hands with the same stops for it. Under anything else the hymn is
8 dB softer.

The motifs, distances and moves of the moving voice are counted in ten of those
preludes (public domain; see [credits](../../CREDITS.md)) by
[their recipe](../../tuning/right-hand/README.md); the rest is set by hand, in the same
place.

Ornaments go on the melody, not on the voice: improvise them after both hands.

## Expression

`improvise::expression` reads the notes alone, so a song without a single dynamic mark gets it
too; on a track with dynamics it comes on top, and applied twice it is added
twice. The same track and seed give the same result. It shapes a melody and a
harmony on every instrument but the organ and the harpsichord, whose keys sound
as loud however they are struck; their tracks, and those of other styles, come
back as they are.

`strength` is the share of the amounts below, from 0, the track as it is, to
1, plain to hear. The amounts are set by judgement; at 0.5 a piano's high
notes stand out about as much as pianists have them, the phrases more. The
voice's are set after recordings of a choir and a quartet
([credits](../../CREDITS.md)), its high notes too at 0.5 about as singers have
them. More than 1 counts as 1, less than 0 and NaN as 0.

Each event's `gain_db` changes by the sum of these times the strength, here
for the piano:

- **Phrases.** The melody line (in a harmony the given line, else the
  highest note of the upper hand, without a note that lies under higher ones for as
  long as it lasts) is cut at rests of 250 ms or more. A
  part that lasts over 9 s is cut again where time, pitch and rests change
  most (Cambouropoulos 2001), rather near its middle, never into fewer than
  4 notes; each phrase in the same way into parts of 4.5 s or less, up to the start of
  their last note. With that note counted whole, the last phrase of Greensleeves was cut
  for its long last E, and the G on a first beat, now the end of a part, was 1 dB too
  soft. The metre
  counts [as well](#where-phrases-are-cut). A phrase
  of 4 notes or more is an arch for all notes under it: from -1 dB up to
  +0.5 dB at its highest note (at 40 to 75 % of its time) and down to
  -1.5 dB. So is each part, on top: from -2.5 dB up to +1 dB and down to
  -2 dB. Before and after a cut where [no end is heard](#where-no-end-is-heard) it is less.
- **Melody notes** gain 4 dB for each octave above the notes around them, the
  mean of the whole line's mean key and that of the part, at most 3 dB; lower
  ones lose as much.
- **The lower hand** is 4.5 dB softer where the track has a lead, but for
  notes of the given line, and gains 2.5 dB for each octave above the mean of
  its notes within 2 s, at most 2.5 dB; lower ones lose as much.
- **Following**: notes not of the melody swell with it, by the mean of what
  its notes within 1.5 s gain for their pitch.
- **Accents**: 85 % of what the planner adds for an event's weight is taken
  back, as pianists play a downbeat hardly louder.
- **Chance**: up to 1 dB either way, drawn from the track's seed, the
  start and the pitch, whatever the track's `Variation`.

Players of other instruments do more or less of it. The boosts of high notes,
the lower hand's too, are times the share below, and phrases have other
levels at their start, their peak and their end, their parts' on top:

| Instrument | High notes | Phrases, dB | Parts, dB |
|---|---|---|---|
| Piano, plain tone | 1 | -1, 0.5, -1.5 | -2.5, 1, -2 |
| Voice | 5 | 0, 0, -2 | 0, 0, 0 |
| Flute | 0.5 | 0, 0, -1 | 0, 0, -2 |
| Clarinet | 0.3 | 0, 0, -1 | 0, 0, -2 |
| Guitar, harp | 0 | 0, 0, -1 | 0, 0, -2 |

An event's [emphasis](../articulation.md#emphasis) follows the gain it ends up
with, but for the accents, from −1 at 9.5 dB below 0 dB to 1 at 6 dB above,
in steps of 0.25, its own added and the sum held to −1 to 1: louder notes are
also played more strongly. The track's gain, the accents and the levels in a
chord, which the planner adds later, do not count. This is only for an
instrument that has an emphasis, the piano, the guitar, the harp, the flute and the clarinet; on others emphases
stay as they are.

A chord event counts as its highest note, by the upper hand. In a harmony,
times here are written times, divided by `Track::tempo_factor`, but the 9 s.

### Where phrases are cut

Where all notes are equally long, only the pitches say where a phrase ends, and they say
little: in Ode to Joy they cut "Göt|terfunken" and "Tochter|aus". So the metre adds to the
strength of a boundary (`metre` in `expression.rs`), on a scale where a leap adds up to
0.25 and a long note up to 0.5:

- **0.2 halfway** through what is cut, to 3 %, counted to where its last note ends or to
  where the next phrase starts.
- **0.2 on the same weight** as the first note of what is cut, where both notes have one
  (`TrackNote::weight`). On another weight nothing is added, halfway neither.

The amounts are set by judgement, looking at folk tunes of
`tuning/chords/sheets-train.txt`, played at 200 and 120 quarter notes a minute. The table
is for the 90 of the Public Domain Song Anthology (CC0) alone, without those from PDMX, to which
[nothing is fitted](../../tuning/chords/README.md#pdmx). No phrases are marked there, so two signs
of them were counted: cuts a whole number of times two bars after the first note, and, of
the cuts with one written rest within four notes, those at the rest. The rests were closed
first, so that the cut had to be found without them.

| | Two bars, at 200 | at 120 | At the rest, at 200 | at 120 |
|---|---|---|---|---|
| Without the metre | 46 % | 37 % | 77 % | 64 % |
| Halfway alone, no weights | 52 % | 44 % | 80 % | 68 % |
| Both, weights 1 on the bar line and 0.3 elsewhere | 55 % | 48 % | 78 % | 67 % |

With 0.5 for halfway fewer cuts were at the rests: without weights 70 % and 58 %.

### Where no end is heard

A line cut only because it is long has no end there that a listener would hear: the last
note before the cut just sounds too soft. So the fall before a cut, and the rise after
it, are whole only where a rest of 250 ms follows or the last note is twice as long as any before it in
its phrase or part. Where it is no longer than the longest, 30 % of both is left
(`LEAST_ARCH`), by judgement (Claude; Lars found it "pretty good" on a guitar and a piano,
1 January 2027); in between it grows evenly.

Plain notes 1 dB or more softer than both neighbours, in 30 tunes by
[chiff-check](../../crates/chiff-check/README.md#does-a-tune-come-out-even) (January 2027):

| | Before | After |
|---|---|---|
| Nylon guitar | 32 of 1161 | 17 |
| Steel guitar | 29 of 1161 | 17 |
| Harp | 25 of 988 | 10 |
| Piano | 7 of 994 | 3 |

Most left on the guitar are held for a second or more, as ends are. With the fall alone lessened the
piano had 28: its next part still started 2.5 dB softer.

## Unevenness

`improvise::unevenness` draws two numbers for each note of a chord, from bell curves of
standard deviation 1 cut at 2: how hard its key is struck or its string plucked, *a*, and
chance, *b*. At a strength of 1:

- **Loudness**: 2 dB × *a* on `gain_db`, but not on the organ and the harpsichord.
- **Emphasis** follows that gain as in the expression, in steps of 0.25.
- **Time**: 8 ms × (0.5 *b* − 0.85 *a*) later, held to ±14 ms. A hammer thrown harder arrives
  sooner, and most of what pianists' chords are apart comes from how loud each note is
  (Repp 1996, Goebl 2001).

The guitar and the harp have 3 dB × *a* and, held to ±12 ms, 6 ms × *b*: a string sounds when
the finger leaves it, however hard it was pulled. At a half that is as far apart as the
strings of a harp's chord event with a seed ([the harp](instruments/harp.md#chords-placed-note-by-note)).

A note struck alone starts later by 7 ms times a draw of its own, and no more of it changes. The
times between the notes of a run then have a standard deviation of 9 ms at a strength of 1. That
of eight professional pianists' scales was about 9 ms, and listeners notice unevenness from
about 10 ms (van Vugt, Jabusch and Altenmüller 2013). The instruments share the figure; we
found none for the others.

The amounts within a chord are set by judgement; we found no figure for the scatter alone.
Decisions:

- **One draw for all three**, as they have one cause on a real piano.
- **Around the written time**, not only later: how far the melody is ahead is the
  [rubato's](#rubato).
- **A step of its own**, not part of the expression or the rubato, as the organ and the
  harpsichord have no dynamics and the rubato also serves other tracks. Nothing asks for it
  by default.
- **The melody is steady in a chord**, so that its line stays as the expression shaped it.
  Alone it moves too, as most runs are melody.
- **Alone only the time moves**: the expression has a chance of its own in the loudness.
- 14 ms and the usual 16 ms of the melody make 30 ms, up to which the planner hears one
  chord. For a longer `melody_lead` the rubato takes less where the chord would fall apart.
- Quick chords keep more than 30 ms between them. Chords with a note written up to 30 ms
  apart are left alone. So are most of a harp's arranged rolls, which vary by themselves; those
  over 30 ms apart move by a few ms more.
- A note that ends where its own key is struck again ends sooner with it. A note
  that ends where one alone starts ends with it, so a legato line stays joined. In a melody,
  where notes must not overlap, one that ends just before does, too. Other ends stay.
- The draws go by the start and the key, so a key that both hands strike stays one.

## Rubato

`strength` goes from 0, none, to 1, much, as a pianist takes who takes a
lot. At 1:

- **Arrivals.** Where a note of the melody is over 1.4 times as long as the
  one before, from start to start, up to 300 ms before it are longer by up to
  49 %, up to 250 ms after it by up to 13 %. In full after 2.5 s since the
  last arrival, a tenth right after it; in full on a metric weight of 1, a
  fifth on one of 0.3 or less, and at three fifths each in a track without
  weights; by chance a fifth more or less, drawn from the track's seed and
  the start. A downbeat the melody runs over is not held back.
- **Phrases**, those of the expression, slow down by up to 13 % within the
  last second.
- **The start** is slower by up to 42 % within the first 500 ms, **the end**
  by up to another 49 % within the last second.
- **Melody first.** Where notes of a harmony with a lead are struck
  together, that of the melody comes 16 ms before the others. On the piano that is
  times 1 + *d* / 9 dB, where *d* is how much louder its `gain_db` is than the mean of theirs,
  from 0 to 30 ms. Most of what pianists' melodies are ahead comes from the harder touch
  (Goebl 2001). The planner has the melody 9 dB over a note under it, so the lead goes with
  the whole difference, and a track without dynamics keeps its 16 ms. An organ's or a
  harpsichord's keys do not sound sooner the harder they are struck, nor does a plucked
  string: there it stays 16 ms, as it does where a `melody_lead` is given.

A phrase makes up for its stretches evenly, so that the next starts at its
written time and nothing drifts; only the end comes late. The amounts are set
by judgement.

`Rubato::apply` moves the starts and ends of events, a given lead, the pedal, the
sections and the fade-out. Notes starting together as a chord of a harmony keep their
distances. It finds the melody of each track it plays; `Rubato::at` knows nothing of
it. In a harmony played faster than written (`Track::tempo_factor`) a `melody_lead`
is that much less. The melody comes at most 30 ms before the next note of its chord, so
less early where that note is written later.

## Ornaments

Ornaments fill the time of the note, from its start on, but for a rolled chord. Beyond
the [table](../arranging.md#playing) of what each plays:

- A trill has at most 12 notes; on a note under 350 ms it is note, above, note.
- A roll is in thirds of the note; under 405 ms from the first above on, under 270 ms
  a cut.
- One leans for half the note, two thirds of a dotted one; the note is 5 dB softer.
- What it leans on is the note before, where that is a semitone or a tone away, whatever
  the scale: after a G sharp an A is leaned on from G sharp, also where the tune has G.
- A `PortDeVoix` leans for half the note, dotted or not, at most 500 ms; the mordent's two
  notes last 70 ms each, on the organ up to 125, and the note is held at least twice as
  long as one of them.
- The notes of a rolled chord lie 22 ms apart, those of a falling one 45 ms.

A short note of a cut, a
strike or a roll lasts 45 ms, one of the others 70 ms, both 90 ms on the
voice, which glides from note to note, and at least 5 ms more than the notes
of a chord of a harmony may lie apart. On the harp each lasts up to 100 ms
where the note leaves room, and its string is stopped as the next speaks, as
every string let go. That is about what the graces of the Irish harp take that
Bill Taylor and Simon Chadwick play on
[earlygaelicharp.info](https://www.earlygaelicharp.info/Irish_Terms/) after
Bunting (1840), who says which strings are stopped: at the slow pace of a
demonstration, the quickest short note lasts 100 ms and the others mostly 120
to 230 ms, and each is 10 dB down 10 to 50 ms after the next sounds. They were
timed to check these round values, not fitted. The notes added are 3 dB
softer, but for the first of a trill and a turn. On the organ no note is softer,
those of a shake and one leaned on neither, nor on the harpsichord. On the harp they are as loud
as the note: in the same demonstrations the short notes lie mostly between 6
dB below the last of their ornament and 4 dB above it, the median even with
it, that of the quickest 3 dB above. The note above or below is the next of
the `scale`, which says of each of the twelve pitch classes, from C to B, whether
it belongs; `Key::scale` of `chiff::arrange` gives that of a key, in minor with the
minor seventh alone. Without a scale it is a semitone or
a tone away, whichever the track sounds more, so it fits any mode; for a note
the tune leaves out its fifths decide. A cut on a note that the melody steps
down to takes the next higher instead, as the note above has just sounded. An
ornament that finds its note too short leaves it as it is.

On the guitar `slurred` (`plan/ornaments.rs`) marks the notes hammered on or pulled off
with `Join::Slur`; all by judgement. Slurred from end to end, the note held after a trill
came 9 to 14 dB below a pluck. So it is plucked anew after more than two slurs, and a
trill on an upper note once the string has sounded for 300 ms; a note leaned on for as long
is left by a pluck.

Each slurred note of an ornament is raised for the slurs since its pluck, the first two at
most: by 4 dB where hammered on, by 7 dB where pulled off (`HAMMERED_DB`, `PULLED_DB`).
That is about what a slur takes from it. Without that the end of a short trill, two slurs
from its pluck, came about 11 dB below the plucked one in Greensleeves (nylon, B4), and the
whole mix dropped by 5 to 8 dB there, which was heard as notes cancelling. They did not: no
note of the tune lost more than 2.5 dB of its first two partials to the other strings. The first note plucked 3 dB
stronger did not mend it, as the drop after it grew. Now the note an ornament ends on is at
most 4.5 dB softer and 5 dB louder than plucked, from A2 to E5. Slurs written by hand are
not raised.

A note hammered on right after the pluck that is not the last, as the middle one of a
short trill, is raised by 4 dB more (`PASSING_DB`): it has no attack, came 2 to 5 dB below
the plucked one, and the trill stumbled. Lars compared versions of the last trill of
Greensleeves by ear (2027-01-01): this one, all notes plucked and the tune without its
accompaniment were better than without the 4 dB. Hammered on after a pull-off, a note is loud
enough without.

A wind under `Join::Auto` slurs a note under 120 ms, so the first note of an ornament
would take the tongue off a note that has one. Where the note as written is tongued
right after another, the first of its ornament is therefore given the quickest
tonguing, 0.3 of the attack on the flute, 0.4 on the clarinet; but not a cut, a strike
or a roll. The notes after it carry a mark of their own (`TrackNote::goes_on`) that
slurs them, however long: a leaned note goes over into its note without a tongue. The
last one counts as long as the note written (`TrackNote::stands_for`), so that the note
after it is tongued where it was. The cello goes by the same marks, with its own limit
of 180 ms and a turn of the bow for the tongue. As it phrases a melody by its pitches, each
note of an ornament also keeps the pitch of the note written (`TrackNote::ornaments`): a
trill from above was taken for a higher note, became the climax of its phrase and came out
up to 10 dB louder. The
same mark holds the organ's notes legato whatever the touch: detached, a note of 45 ms
was faded out some 30 dB down, before its pipe spoke.

A shake, a short one, striking up and the harp's mordent go from loud to soft and
from slow to fast, the first note on the beat and as loud as the note written. On
a note of 900 ms a shake's last 115, 85, 70 and 60 ms, at 0, −2, −3 and −4.5 dB,
and the note is then held at −4 dB; on a longer note they are slower, by up to
half, on a shorter one quicker, by up to a fifth. At least a third of the note's
time is left for it to be held. That is the advice of the harpist
[Andrew Lawrence-King](../../CREDITS.md); the numbers were set by ear.

The notes of a second voice and of a rolled chord are 5 dB softer than the note,
those of a falling chord 4 to 5 dB, also under a lead, whose chords the planner
would else play softer still. A melody with them becomes a harmony of
`Lead::Equal`. On an instrument of one note at a time they are not played. A
rolled chord comes up to 66 ms before the beat, so that the tune stays in time;
at the start of a track, where there is no time before, the note comes as much
later. Every other ornament starts on the beat.

`ornaments` adds more or fewer by `amount`, 0 to 1, never on two notes
in a row but in the style of a harpist, each drawn from the track's seed, the note's start and its pitch, so a
repeat of a tune is ornamented a little differently, and in the style of a
harpist more, and otherwise than before.

- **`Classical`**, trills and mordents. How likely each is depends on the note's
  length in beats, its place in the bar and how the melody comes to it and goes
  on, fitted to 1016 trill and 118 mordent signs among 160 883 notes of
  18th-century scores of the [Mutopia Project](../../CREDITS.md)
  (CC0). A trill is likeliest on a dotted note on a beat with a step down after
  it. Fitted to half of the composers and tried on the others, it ranks a note
  with a trill above one without in 83 of 100 pairs. At an amount of 0.5 the
  odds are 4.5 times those of the scores, which count the notes of every part:
  by judgement. A left hand gets some too where it has a line of its own, one
  note at a time and at least one move in five a step, as `Figure::MovingBass`:
  at 0.34 times the odds. In the keyboard pieces of the same scores the notes
  below G3 have 93 ornaments and would have 272 if they had them as often as the
  notes from E4 on of the same lengths. Chords, whole or broken, get none, and
  both hands never have one at once.
- **`Folk`**, cuts, strikes and rolls, as in Irish music. At 0.5 a dance
  tune has about as many as Irish flute players add, by counts published on the
  recordings of ITM-Flute-99: in 79 of them, of 15 310 notes, 15 % were cut and
  4 % struck; those of six players had about 6 % rolled; most of the short notes
  last 30 to 70 ms (Köküer, Ali-MacLachlan, Jančovič and others, among them
  *Curating and annotating a collection of traditional Irish flute recordings to
  facilitate stylistic analysis*). The recordings themselves, without a
  licence, were not used. Where they go is by judgement: cuts on beats and
  between notes of one pitch, strikes after a note above and never after a
  step up, rolls on beats held for a beat or more.
- **`Galant`**, the usual style of the flute, the clarinet and the cello, after J. J.
  Quantz's flute book ([credits](../../CREDITS.md)), read in the French edition of 1752.
  Its plates were not at hand, so what the figures alone show is left to what the text
  says of them. What was taken over:

  | Quantz | Here |
  |---|---|
  | A long note after short ones, of the chord, wants a leaned note (VIII, 12) | `LeanAbove`, `LeanBelow` on a note at least 1.5 times as long as the one before, on a beat and of the chord |
  | Leaned from the side the tune comes from, for half the note, two thirds of a dotted one, the note softer (VIII, 3, 4, 7, 8) | the same |
  | With a leaned note from above a half trill, from below a mordent or a turn; after a leap, where one cannot lean, a mordent-like beat (VIII, 14, 15) | in place of it: `ShortShake` coming down, `Mordent` or `Turn` coming up, `Mordent` after a leap |
  | The small graces are gay, leaning is tender (VIII, 16) | leaning is cheaper where a beat lasts 750 ms or more, the graces where it is shorter |
  | Few, as spice in a dish (VIII, 19) | at an amount of 0.5 about a note in ten |
  | A trill starts with a leaned note and ends with two small notes, though only the sign is written (IX, 7) | `ClosedTrill` |
  | A closing trill has eight notes to a pulse, 80 a minute, a short one in quick pieces ten or twelve (IX, 6; XVII, vii, 55) | 94 ms a note, on a note under 750 ms 70 ms |
  | The trill is even (IX, 5), its first note tongued, the others slurred (IX, 8) | the same |
  | A tune is played as written at first, richer the first and more so the second time it comes back, then nearly plain (XIV, 14) | the cost of an ornament, by how often the tune came before |

  Not taken over: passing leaned notes between falling thirds, which take their time
  from the note before (VIII, 6); the short leaning before a trill on a dissonance
  (VIII, 10), as `play_ornaments` does not know the chords; a leaned note that puts its
  own into the rest after it (VIII, 11); trills slower in low octaves, which he leaves
  open (IX, 6); and the swell of a long note with a finger vibrato (XIV, 10).

  By judgement, not from Quantz: the first note of a closing trill lasts at least a
  quarter of it, the others are 1.5 dB softer; the last note of a tune gets none, and the
  note of the tonic that ends a phrase is not leaned on, nor any without chords heard, as
  for the harp; and all costs. Phrases and repeats are heard, and the cheapest way found,
  as for the harp. A closing note long enough for a whole trill that has none costs, a
  shorter one may have a `Trill`. A left hand with a line of its own gets the trills and
  mordents of `Classical`.
  On the cello it takes the place of `Classical`, whose mordents fit least: the six
  suites of Bach have 79 trills, a dozen small notes and no mordent or turn among some
  18 000 notes, counted in the editions of the Mutopia Project. B. Romberg's school for
  the violoncello ([credits](../../CREDITS.md)) says of the beat that it "is no longer found in
  its original form", teaches the leaned note and the trill, and changes how they
  are played:

  | Source | Here |
  |---|---|
  | A leaned note takes half of the note, also of a dotted one (Romberg) | half; two thirds of a dotted one put off the next note of a tune in 6/8 |
  | The trill is slower than a violin's, and slower the lower it lies (Romberg; Quantz, IX, 6, slower in low octaves) | 85 ms a note at the least, the same on every string |

  By judgement: its closing trill is held first for a quarter of the note, gathers pace
  over two notes and slows a little for its last two; it goes up and back at least twice
  and needs a note of 890 ms. At 70 ms a note it fitted one of 450 ms, as six even
  notes of which none was held, and sounded like a slip. A shorter note may have a
  `Trill`, which leans a little on its first note. The bow presses on a held first note
  and eases into the note itself ([cello](instruments/cello.md#sound)).
- **`Harpsichord`**, the usual style of the harpsichord. How often which ornament comes
  where is fitted to the signs F. Couperin, J.-Ph. Rameau and J. S. Bach wrote in 17
  pieces: [its recipe](../../tuning/harpsichord-ornaments/README.md) has the counts, the
  method and how near it comes. At an amount of 0.5 it plays as many as Rameau and Bach
  wrote, at 1 as many as Couperin. On four quarter-note tunes that is a note in seven and
  one in four; fewer in quick ones.

  How each is played is after C. P. E. Bach's *Versuch* (1753, chapter II, by part and
  paragraph) and Couperin's *L'art de toucher le clavecin* (1716)
  ([credits](../../CREDITS.md)). The music examples of the print of Bach's book could not
  all be read, so that some rests on the text alone.

  | Source | Here |
  |---|---|
  | Every trill starts on the note above; one of some length is held on it, then beats, then stops (Couperin); one on a longer note ends with two small notes, but hardly before a step down (Bach iii, 13, 16) | `ClosedTrill` where a phrase closes and on a note of two beats or more before a step up, else `Trill` |
  | A quick trill is always better than a slow one (iii, 7) | 70 ms a note, however long the note |
  | The half trill only on a falling second, extremely quick (iii, 32, 34) | a trill on a step down is a `ShortShake` where the note is under two beats, its two notes 72 and 52 ms |
  | The mordent never on a falling second (v, 4) | none on a step or a third down: the scores have 2 of 35 there |
  | Notes are leaned on from below only by the note before (ii, 10), for half the note, two thirds of a dotted one (11) | the same; before a mordent at most 500 ms, by judgement: Couperin writes an eighth even before a long last note |
  | After leaning from below a mordent (Bach v, 5; Couperin's *port de voix*), on the beat (Couperin) | `PortDeVoix`, on a note too short for it `LeanBelow` |
  | A small note between two a third apart (Couperin's *coulé*) | `LeanAbove` on a third down |

  Where book and scores differ, the scores decide: Bach wants most mordents in the
  bass before a leap down (v, 10) and gives the turn many places (iv); the bass of
  Couperin's pieces has trills on steps down too, and the scores have hardly a turn, so
  this style has none.

  Not taken over: Couperin's trills that quicken by degrees, as Bach wants them even (iii,
  7); long mordents, turns after the note and trills from below or with a turn before
  (Bach iii, 22 to 28); Couperin's delayed and shortened notes (*suspension*, *aspiration*),
  which are no ornaments of notes. A leaned note is to be louder than the one after (ii, 7):
  a harpsichord cannot.

  Phrases, repeats and the way through the tune are as in `Galant`. But a kind is not
  avoided after itself, as the composers rather repeat it, and a note is leaned on from
  below also where the tune comes home, as Couperin ends his preludes.

  The harpsichord accents mostly by time and holds the notes on weak beats short. All notes of
  an ornament are as loud as the note's weight makes it (`TrackNote::loud_as`). In an ornament
  only the last one is: each of a trill held for 82 % would leave holes in it.
- **`Hymn`**, the usual style of the organ, after three German books for organists
  ([credits](../../CREDITS.md)):

  | Source | Here |
  |---|---|
  | To vary the tune and break it into runs while the congregation sings is tasteless (Adlung 1758, pp. 681–684) | the tune is plain |
  | Between the lines an interlude lets the singers breathe and makes the lines clear (Knecht 1795, III, pp. 153–165) | a run on the last note of a line |
  | Some play none, some too much; the middle is best (Adlung) | at an amount of 0.5 three lines in four, at 0.67 all |
  | It must not make the congregation wait, and ends in time for the next line (Adlung; Petri 1782, pp. 307–310) | it takes its time from the last note, and the next line starts when written |
  | The last note is held for three half notes, and the next line starts on the fourth (Petri) | a run only where the track holds that note for 1.5 beats or more |
  | It leads into the melody and the harmony that follow (Knecht) | the run arrives beside the next note and goes with what sounds under it |
  | The easy kinds: one or a few leading notes, or a simple short run (Knecht) | one or two notes a division long, or three half as long |
  | Longer and quicker runs for cheerful melodies (Knecht), none quick in hymns of mourning, penitence and passion (Adlung, Petri) | seven notes where the last note lasts 2.9 beats, never in minor where a beat lasts 750 ms or more |

  Not taken over: the bass lifted while the treble runs (Petri, Knecht), as an ornament
  changes only its own note; runs doubled in thirds or sixths and whole chords (Knecht);
  the time added between lines, which the track sets.

  By judgement: how often each kind comes, the shortest note of 100 ms, and minor and
  slow for sad, as chiff does not know the words. Knecht's examples could not be read in
  the scan at hand, only his text. The books are German and Lutheran; French organists
  were not looked at. In England the tune was ornamented for the playing-over before
  the singing, and interludes were less common (H. Grace, The Musical Times, September
  1917).

- **`Coloured`**, a chorale tune alone on a stop of its own, as Buxtehude and Bach set
  it in their ornamented chorale preludes. Adlung, too, keeps varied tunes for the
  prelude (pp. 685–687). [Its recipe](../../tuning/organ-solo/README.md) counts four of
  them.

  | Counted | Here |
  |---|---|
  | A third of the beats is one plain note | at an amount of 1 as many stay plain, at less more |
  | Runs of one to seven notes in a beat of four or eight parts | the same, as often, on notes of 0.9 beats or more that start on a beat |
  | Mordents, notes leaned on | the same, as often |
  | How a run moves: mostly by step, seldom to and fro between two notes | the way of least cost, `plan/runs.rs` |

  By judgement: trills close the lines, 1.8 times `amount` of them; a kind right after
  the same is 0.3 times as likely; on the last note of a line a run has at most three notes;
  notes are leaned on only within a third of the note before.

  No note of a run lasts under 200 ms: where eighths of a beat would, the run has half as
  many, twice as long, and where quarters would, two beats are taken as one. What cannot
  be played so leaves the note plain. That follows the tempo organists take. The
  commonest note of three of the preludes, from the length of recordings (BuxWV 185 was
  found in none):

  | Prelude | Lasts | Commonest note |
  |---|---|---|
  | BWV 622 | 4:24 to 5:05 (Walcha, Koopman, Hurford, Alain), 6:12 in an arrangement | 32nds, 345 to 485 ms |
  | BuxWV 208 | 2:28 (Saorgin), 2:47 (Stella) | 16ths, 285 to 320 ms |
  | BuxWV 209 | 2:06 to 2:42 (Saorgin, Herrick, Shiina, Stella) | 16ths, 225 to 290 ms |

  Earlier runs of 113 ms and mordents of 70 ms sounded heavy and were mostly the onsets
  of the pipes.

  Not taken over: dotted and other uneven rhythms, 39 of 201 beats; trills within a
  beat; runs that fill a rest.

- **Runs** (`Ornament::Run`) are found at playing (`plan/runs.rs`). Every note of the
  scale has a cost: its move, counted as above; a dissonance with a lower note on the
  stronger half of the notes; a note that crosses a lower voice; one far outside of the
  two notes joined; a leap over a third into the next. The cheapest whole way is played,
  of 64 followed at once. The seed moves the costs, so that verses differ. Where a lower
  voice sounds the leading note of a minor key, the run takes it as well. The costs of
  the moves are counted, the others by judgement.
- **Trills, mordents and turns on the organ** have notes of up to 125 ms, on short notes
  down to 70 ms as elsewhere. Rendered alone, the Principal 8′ comes within 1 dB of its
  full level after 110 ms at D4, 80 ms at G4 and 65 ms at D5, the Gedackt after as long.
  Quantz, too, asks for a slower trill where a room resounds, as quick ones blur (IX, 2).
  Cuts, strikes and rolls stay as short as elsewhere.
- **`Harp`**, the style of both harps: shakes, notes struck up to or leaned on,
  mordents, second voices and chords. What goes where follows what
  [Andrew Lawrence-King](../../CREDITS.md) advises for Irish and 18th-century
  music: a phrase closes with a shake, on the note above its last or the one
  below, and a longer note has a longer one; a long last note reached from below
  is struck up to; one leans on a long note after a shorter one, for half of it; and
  few and short ornaments suit a modern harp. The last chord may fall from the
  top down, as Bunting (1840) describes.

  Pass the whole song as one track. Where its phrases end need not be said: each
  note sounds more or less like an ending, by how long it is until the next
  beside the longest nearby, more on a strong beat and on a note of the tonic's
  chord, and least at the start of the tune. An ornament that closes a phrase, or
  opens the next, is cheaper the more it does.

  Every ornament has a cost on every note and one after another, and the cheapest
  way through the tune is played. An ornament costs more the more of its kind were
  played just before, which fades over about 8 s, so that phrases differ. Where at
  least eight notes come again with the same pitches and rhythm, the first time is
  a little plainer and the later ones richer, and the ornament of the time before
  costs more on the same note. A closing note without a shake costs too; two
  quick ornaments in a row cost much; none quick goes on a note under 300 ms or
  one played again. The seed moves each cost, enough that another seed gives
  other ornaments. The costs were set by judgement and by ear on folk songs, not
  fitted. `amount` is the price of each ornament: at 0.25 a phrase of those songs
  had 1.2, 15 % of its notes, at 0.33 it had 1.5, at 0.5 2.2, at 0.75 3.6 and at 1
  4.9, 60 % of its notes. 0.33 is recommended, and the default in JSON; the other
  styles have 0.5 there.

  Second voices and chords take the notes of the harmony: that given to
  `ornaments`, else one found as by `track_key` and `track_chords`. A phrase
  alone hardly tells its key, so give the harmony where it is known. A
  note of a chord that is not of the key and not in the tune is left out. Second
  voices are 3 to 9 semitones below the note, chords only where the track is the
  melody alone, as a left hand has its own. Notes are leaned on only over a left
  hand, as without a chord to rub against they sound wrong, and not where the tune
  ends a phrase on the tonic, which would come late.
