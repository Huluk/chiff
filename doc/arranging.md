# Arranging

What chiff can add to a tune: a left hand, a fuller right hand, a guitar's own
accompaniment, chords, a guitar's strums, ornaments, and the loudness and timing a player would give it. Each step takes a
[track](tracks.md) and gives back a track, or something to apply to one, so you
can look at the result, change it or leave it out.

```rust
// 4/4 at 120 beats a minute: a bar each 2 s, 8 of them.
let bars = Bars::new((0..=8).map(|i| Micros(i * 2_000_000)).collect(), 4);
let key = Key::new(0, Mode::Major); // or that of track_key(&track, &bars)?
let harmony = Harmony::new(key, track_chords(&track, &bars, key)?);

let track = right_hand(track, &bars, RightFigure::Fuller { amount: 0.5 }, &harmony)?;
let track = left_hand(track, &bars, Figure::Broken, &harmony)?;

let rubato = improvise::rubato(&track, 0.5);
let signs = ornaments(&track, &bars, OrnamentStyle::Classical, 0.5, Some(&harmony));
let track = improvise::expression(track, 0.5);
let track = play_ornaments(track, &signs, Some(key.scale()));
let track = rubato.apply(improvise::unevenness(track, 0.5));

timeline.add(Part::track(&session, &track)?)?;
```

Use any of these steps alone, but keep their order: right hand, left hand,
rubato made, ornaments chosen, expression, ornaments played, unevenness, rubato
applied.

The hands, the chords and the choice of ornaments are in `chiff::arrange`, behind
the cargo feature `arrange`; the rest needs no feature. In C, Dart and JavaScript
a track asks for the same steps [in its JSON](dev/json.md#sessions-and-tracks).
The same input gives the same result every time. What the results are fitted to
and how good the guesses are is in
[how arranging works](dev/arranging.md).

`Bars` says where each bar starts and how many beats it has; in 6/8 two, with
`.division(3)`. An upbeat before the first is allowed.

## Chords

A `Harmony` is a key and chords, each from its start to the next one's. Give the
ones you know:

```rust
// D Dorian; D minor for 4 s, then C major seventh.
let harmony = Harmony::new(Key::new(2, Mode::Dorian), vec![
    (Micros(0), Chord::new(2, ChordKind::Minor)),
    (Micros(4_000_000), Chord::new(0, ChordKind::MajorSeventh)),
]);
```

Or let chiff find them:

- `track_chords(&track, &bars, key)` for a track. It reads the melody alone and
  takes any instrument.
- `track_key(&track, &bars)` guesses the key, major or minor, where you do not
  know it; `None` without a note.
- `key(&tune)` guesses it for a [score](#chords-for-a-tune): major, minor or
  Dorian.
- `chords(&tune, key)` for a [score](#chords-for-a-tune), which says more than a
  track.

There is one key for a whole track. Where a song changes key, pass the part in
each key as a track of its own, with its bars.

### Chords for a tune

A `Tune` holds what a score has and a track has not: ticks instead of times, the
metre and its changes, phrases, caesuras, and whether it is chant.

```rust
// C E G E, G B D B, C in 4/4, 480 ticks to a quarter.
let keys = [60, 64, 67, 64, 67, 71, 74, 71, 60];
let notes = keys.into_iter().zip(0..);
let notes = notes.map(|(key, i)| TuneNote::new(key, i * 480, 480)).collect();
let found = chords(&Tune::new(notes, 480), Key::new(0, Mode::Major))?;
```

Chords change at the bar line, and at the half bar in 4/4, 2/2, 6/8 and other
bars with two halves of a dotted quarter note or more. In chant, which has no
bars, they are few and change only where a neume starts. An upbeat of at most half
a bar has no chord.

Do not know the key? Ask for it:

```rust
let tune = Tune::new(notes, 480).signature(-1); // one flat, if the score says so
if let Some(key) = key(&tune)? { // D minor, F major or G Dorian
    let found = chords(&tune, key)?;
}
```

`key(&tune)` goes by how long each note is, not by the bars. It gives:

| The tune has | The key |
|---|---|
| no `signature` | major, minor or Dorian; Mixolydian is never guessed |
| a `signature`, its sharps or, below 0, its flats | the major, minor or Dorian key with these |
| a `signature` of 0 that its notes speak against | as without one, since many files say 0 that know no key |
| fewer than six notes | leans to the first one as the tonic: a single C is in C major |
| no notes | `None` |

`downbeat(&tune)` guesses the first bar line where the score does not say.

### Kinds of chord

`Chord::new(root, kind)` takes the root as 0 to 11, from C to B:

| | `ChordKind` |
|---|---|
| Three notes | `Major`, `Minor`, `Diminished`, `Augmented`, `SuspendedSecond`, `SuspendedFourth` |
| Four | `Seventh`, `MinorSeventh`, `MajorSeventh`, `HalfDiminished`, `DiminishedSeventh`, `SeventhFlatFive`, `Sixth`, `MinorSixth`, `AddedNinth` |
| Five | `Ninth`, `MinorNinth`, `MajorNinth` |

A chord over another bass, as D/F♯, is `Chord::new(2, ChordKind::Major).bass(6)`.
The bass may be any note. [Strums](#strums) and [voicings](#voicings) play it; the hands and
the fingerstyle guitar find basses of their own, and leave a ninth out.

`chords` itself finds only major, minor and diminished chords and sevenths.

### Voicings

`voicings(&chords)` says which keys to play chords on, for when you know yourself when and
how they are struck. It needs no melody, bars or key, so it also serves chant, songs
without a metre and a single chord.

```rust
let row = [Chord::new(0, ChordKind::Major), Chord::new(9, ChordKind::Minor)];
assert_eq!(voicings(&row), [[48, 52, 55, 60], [45, 52, 57, 60]]);
```

- The lowest key is the root, or the chord's own [bass](#kinds-of-chord), from E2 up. The
  whole chord lies close above it, from E3 up, sixths, sevenths and ninths too.
- Each chord takes the inversion nearest the one before in the list. So give a song as one
  list: a chord alone, or at the start of a phrase, may lie differently.
- To play them under a melody in the same track, make them notes of `Hand::Lower`.

## Left hand

`left_hand(track, &bars, figure, &harmony)` writes a left hand under a melody, on
the piano, the harpsichord, the organ and the harp. `Figure::usual(&instrument)`
gives the usual figure for each. A guitar plays [fingerstyle](#fingerstyle-guitar) instead.

| `Figure` | What it plays | Usual for |
|---|---|---|
| `Broken` | root, fifth, octave (or seventh) and tenth, and back, ringing on | piano |
| `BassAndChords` | the root on the first beat, the chord on the others | |
| `Held` | a triad struck at once | |
| `Hymn` | bass, tenor and alto, each led by small steps; the bass is for the feet, so the three may lie more than a hand apart | organ |
| `MovingBass` | one line, a note a beat, as in harpsichord music | harpsichord |
| `OpenFifths` | root, fifth and octave one after another, no third: 1-5-8 to folk harpists; fits a tune in any mode | |
| `OpenChords` | root, fifth and tenth let ring, and a figure that rises where the tune holds a note | concert harp |
| `Rising` | close triads in the octave under the tune, and the rising figure | |
| `StrongAndWeak` | a rolled chord on the strong beat, a softer one on the weak | folk harp |

A figure starts anew with each chord and each bar. The last chord is held. A note
that would come within a minor third of the melody is left out, and `MovingBass`
rests where the melody goes too low for it.

It is refused with a [`HandError`](errors.md#errors-of-a-hand) on another
instrument, for bars out of order, and where the track has a lower hand already.

## Right hand

Notes under the melody, for the hand that plays it. Write them before the left
hand, and give both the same `Harmony`. The melody stays as it is, and nothing
goes below G3.

`right_hand(track, &bars, figure, &harmony)` adds what `figure` says, on the piano, the
harpsichord, the organ and the harp. `RightFigure::usual(&instrument)` gives the usual one.

| `RightFigure` | What it adds |
|---|---|
| `Fuller { amount }` | one or two notes under many of the melody's, at least 9 dB softer; the piano's alone, and usual there. `amount` goes from 0, none, to 1, two under nearly every note |
| `SecondVoice` | a third or a sixth under each note, as in a duet; usual on the organ and the harp |
| `MovingVoice` | runs on under the melody with a motif that returns, as in Bach's Orgelbüchlein |
| `Suspensions` | is held over into the next chord as a dissonance and resolves a step down; how often depends on the tune, in some never |
| `LuteStyle` | strikes notes of the chord one after another where the melody holds, and lets them ring; usual on the harpsichord |

All but the first add a voice of its own, 4 dB softer than the melody, on the
harpsichord as loud. On the organ a moving voice is as loud as it, and so is a hymn under it, as on one manual: play both hands with the same
stops.

## Fingerstyle guitar

`fingerstyle(track, &bars, &harmony)` has one guitar play a tune with its own
accompaniment:

```rust
let nylon = Instrument::Guitar(Guitar::default().kind(GuitarKind::Classical));
let track = Track::new(nylon, Style::Melody, events);
let track = fingerstyle(track, &bars, &harmony)?;
```

- The thumb plays a bass on the strong beats, the fingers break the chord between
  them. Where the tune is quick they leave it alone. The last chord is played from
  the bass up.
- Every note can be played: one to a string, and all that sounds together in reach
  of one hand. A string rings on until it is plucked again or the hand moves.
- The tune stays as it is. Under notes that no hand can hold with a chord, as below E2 or
  above B5, it is alone.
- **Pitch**: the best place for a tune is from about G3 to E5. A higher one leaves less room for
  low strings; try it an octave or a fifth lower. (Guitar music is written an octave higher
  than it sounds.)
- **Sound**: leave `attack` unset, so that the strings are plucked with a finger.

It is refused with a [`HandError`](errors.md#errors-of-a-hand) on another instrument, and
`left_hand` and `right_hand` are refused on a guitar.

## Strums

`strums(&tune, &chords, &strumming)` has a guitar accompany a
[score](#chords-for-a-tune) by its chords, those `chords` finds or your own:

```rust
let found = chords(&tune, key)?;
let strums = strums(&tune, &found, &Strumming::default())?;
let time = |ticks: i64| Micros(ticks * 500_000 / 480); // 120 to the minute
let events = strums.iter().map(|strum| {
    Event::Chord(strum.track_chord(time(strum.start), time(strum.length)))
});
let track = Track::new(guitar, Style::Strums, events.collect());
```

### Styles

Choose how it strums with `Strumming::default().style(StrumStyle::Rock)`:

| `StrumStyle` | In 4/4 | Goes with |
|---|---|---|
| `Folk`, the default | down and up, [by the metre](#strokes-of-folk) | most songs |
| `Jig` | as `Folk`; its own in 6/8, 9/8 and 12/8 | jigs, slip jigs and other quick tunes in threes |
| `Calm` | a stroke down on each beat, left to ring | slow songs |
| `BassAndStrum` | a bass string on 1 and 3, the root and then its fifth, the chord on 2 and 4 | country, dances, waltzes |
| `Rock` | down on every eighth, [muted by the palm](instruments/guitar.md#palm-mutes) but on 2 and 4 | rock and pop |
| `BossaNova` | the thumb on 1 and 3; the fingers pluck the chord on 1, the *and* of 2 and 4, in the next bar on 2 and the *and* of 3 | bossa nova |
| `Habanera` | the thumb on 1, the *and* of 2, 3 and 4, the root and its fifth in turn; the fingers pluck the chord on 3 | habaneras, as La Paloma |

| In other bars | |
|---|---|
| `Jig` | in 6/8, 9/8 and 12/8 down, up, down on the three eighths of each beat, the first the strongest |
| `Calm` | down on each beat; in 6/8 on both |
| `BassAndStrum` | in 3/4 bass, chord, chord, the bass changing between root and fifth from bar to bar; else a bass on each beat and the chord after it |
| `Rock` | in 3/4 open on 2 and 3; else on every second beat |
| `BossaNova` | in 2/4 the pattern of 4/4 twice as fast, as it is often written; else a bass on each beat and the chord after it, plucked |
| `Habanera` | in 2/4, as most habaneras are written, the pattern of 4/4 twice as fast; else as `BossaNova` |

A bar of 3/8 is strummed as one of 3/4, in notes half as long, in every style.

- `Jig` strikes every eighth and drives the tune on. For a slow song in 6/8, as Greensleeves,
  take `Folk`, with two strokes to a beat, or `Calm`, with one.
- For `BossaNova` and `Habanera` take a classical guitar plucked with the
  [finger](instruments/guitar.md). For `Rock` a steel-string one.
- The last stroke is always a whole, open chord, except in `Folk`, which ends as its pattern
  does.
- `Strum::track_chord` hands on all a stroke says. If you make the chord yourself, take over
  `palm_mute` and `spread` too, or `Rock`, `BossaNova` and `Habanera` lose what makes them.

### Strokes of `Folk`

| Bars of | Strokes, on the eighths |
|---|---|
| 3/4 | down on 1, 3 and 5, up on 6 |
| 3/8 | down on each eighth, up on the last sixteenth |
| 6/8 | down on 1, up on 3, down on 4, up on 6 |
| 4/4, 2/2 and others as long | down on 1 and 3, up on 4 and 6, down on 7, up on 8 |
| the same, with a chord that changes in the middle | down on 1 and 3, up on 4, down on 5 and 7, up on 8 |
| 9/8, 12/8 | down on the first eighth of each beat, up on its third |
| any other metre | down on each beat, up half a beat later |

What holds for every style:

- A chord that changes elsewhere is struck there too.
- In `Folk` and `Calm` strokes on a bar line and on a new chord strike the whole grip, the
  others only its upper strings, and softer.
- A softer stroke is struck more gently and sounds duller: `Strum::emphasis`, one value for
  all its strings. Leave it out and it is only quieter.
- A bass string alone is 3 to 5 dB softer than the whole chord, so that it does not stick
  out: chiff makes a chord [as loud as one note](concepts.md#loudness).
- Each string rings until it is struck again or the chord changes. `Strum::length` lasts
  until the last string of the stroke stops, so strokes overlap: the bass of a chord rings
  under the strokes after it.
- After the start of the last note the guitar rings to the end of the tune.
- A caesura is silent.
- Chant has no beat to strum. Its chords are struck where they change and at the start of
  each phrase, in every style, so mark the last note of a phrase with `phrase_end()`.

Besides the `style`, `Strumming` has two things to set:

- `from(tick)`: where the strums start. Below 0 they play before the tune.
- `tuning(table)`: the tuning of your session, if it is not equal temperament.
  Then two strings are struck in place of the grip, the bass with a fifth or a
  third, so that nothing beats.

`grip(chord, &tuning)` gives the keys a guitar plays a single chord with.

## Hands

`split_hands(track)` guesses which hand of a pianist plays each note of a harmony
and sets `TrackNote::hand`. Do it first, as expression and balance look at each
hand by itself. It errs most where the hands share a register, as with broken
chords close under the melody. A chord event shared by both hands becomes its
notes, so the events may be counted anew.

## Expression

`improvise::expression(track, strength)` gives a track the loudness a player
might add unasked: phrases that swell and fall, high notes that stand out, a left
hand that stays under the melody. It changes `gain_db` and, on the piano, the guitar,
the harp, the flute, the clarinet and the plucked cello, the `emphasis` of the notes, and nothing else.

`strength` goes from 0, the track as it is, to 1, plain to hear. At 0.5 high notes
stand out about as much as pianists have them.

- It is for a track without dynamics. On one with them it comes on top.
- It works on a melody and a harmony. The organ and the harpsichord come back as
  they are, as their keys sound as loud, or nearly, however they are struck.
- The cello [phrases a melody](instruments/cello.md#phrasing) by itself, so here it only
  gets the small variations.
- Phrases are found from the notes: rests, long notes and leaps. Give the notes their
  [`weight`](tracks.md#loudness-and-accents) in the bar and they are found better.
- The track's seed varies the levels by up to 1 dB.

`improvise::emphasis_for(gain_db)` is the emphasis it gives a note played so much
louder, for when you know how strongly notes were struck.

## Unevenness

Written notes of a chord start exactly together, all struck alike, and those of a run exactly in
time. Fingers are not so even:

```rust
let track = improvise::unevenness(track, 0.5);
```

- **In a chord** each key is now struck a little harder or softer. A harder one is louder, has
  more `emphasis` and sounds a little sooner. On the guitar and the harp the strings are plucked
  a little apart and not alike, a harder one no sooner. The melody stays as it is.
- **Alone**, as in a run or a broken chord, a note comes a little sooner or later. Its loudness
  stays; [expression](#expression) varies that.

| `strength` | Chords: piano | Guitar, harp, plucked cello | Organ, harpsichord | Notes alone |
|---|---|---|---|---|
| 0 | as written | as written | as written | as written |
| 0.5 | ±1 dB, ±4 ms | ±1.5 dB, ±3 ms | ±4 ms | ±3.5 ms |
| 1 | ±2 dB, ±8 ms | ±3 dB, ±6 ms | ±8 ms | ±7 ms |

These are standard deviations; no note is more than twice as far off. At 1 a run is about as
even as a professional pianist's scale.

- It is for melodies and harmonies on these five instruments.
- A guitar's strums and a harp's [rolls](instruments/harp.md#rolls) are uneven by themselves,
  with another [seed](instruments/harp.md#seed) than 0.
- Notes you wrote up to 30 ms apart stay as they are, as do chord events.
- Call it after the expression and the ornaments, and before the rubato is applied.
- Another seed plays it differently. `Variation::PerSound` is not needed for it.

## Rubato

`improvise::rubato(&track, strength)` is the timing that goes with it: it holds
back before long notes and downbeats, slows at the ends of phrases and lets the
melody come a little before its chord. Make it from the track with the melody and
apply it to all that share its beat:

```rust
let rubato = improvise::rubato(&piano, 0.5);
let piano = rubato.apply(improvise::expression(piano, 0.5));
let claves = rubato.apply(claves);
let cursor = rubato.at(time); // when something written at `time` is played
```

Every phrase starts at its written time, so nothing drifts; only the end comes
late. For more to choose, pass a `RubatoStyle`:

- `slow_ending(false)`: for a piece that is repeated. It ends at its written time.
- `melody_lead(time)`: how much earlier the melody comes, 0 to 30 ms. Without it,
  16 ms times the strength. On the piano a melody louder than the notes under it comes
  earlier still, as its keys are struck harder: twice as much at 9 dB. So apply the rubato
  after the expression.

`cargo run --release -p chiff --example piano_expression -- DIR` renders four
short pieces without expression and rubato, with each and with both.

## Ornaments

Two steps: `ornaments` chooses them, `play_ornaments` plays them. Between the two
you can change the list, or print it as signs.

```rust
let style = OrnamentStyle::usual(&track.instrument);
let signs = ornaments(&track, &bars, style, 0.33, None);
let track = play_ornaments(improvise::expression(track, 0.5), &signs, None);
```

### Choosing

`amount` is how many, from 0 to 1; a repeat of a tune is ornamented a little
differently.

- `OrnamentStyle::Classical`: trills and mordents, as in 18th-century scores. A
  left hand with a line of its own gets some too.
- `OrnamentStyle::Folk`: cuts, strikes and rolls, as in Irish music. At 0.5 a
  dance tune has about as many as Irish flute players add.
- `OrnamentStyle::Galant`, the usual one of the flute, the clarinet and the cello: a trill
  closes a phrase, long notes are leaned on, and there is a half trill, a mordent or a turn
  now and then, as in Quantz's flute book of 1752. 0.5 is a good amount. Pass the whole
  song as one track. If chords sound with it in another track, pass them as
  `Some(&harmony)`: without, a melody alone gets no leaned notes.
- `OrnamentStyle::Hymn`, the usual one of the organ: the tune stays plain, as for a
  congregation that sings it, and a short run leads from one line into the next. At
  0.5 three lines in four get one, if their last note is long enough. A slow hymn in
  minor gets none of the long runs.
- `OrnamentStyle::Coloured`: a hymn tune played alone on the organ, on a stop of its own
  over softer voices. Its long notes break into runs, with mordents, notes leaned on
  and trills that close the lines. At 1 it is as rich as chorale preludes of Buxtehude
  and Bach, at 0.5 half so. Meant for slow tunes, on one clear stop such as the Principal
  8′ over the Gedackt: more stops make the runs heavy.
- `OrnamentStyle::Harp`: shakes, leanings, second voices and chords, chosen over
  the whole tune: phrases close with a shake, and what comes again is richer the
  second time. 0.33 is a good amount. Pass the whole song as one track, and the
  harmony, `Some(&harmony)`, where you know it, as a phrase alone hardly tells its key.
  `Classical` and `Folk` do not read it.
- `OrnamentStyle::Harpsichord`, the usual one of the harpsichord: trills where the
  tune comes down, mordents and notes leaned on where it goes up, as often as composers
  wrote them. At 0.5 there are as many as in pieces of Rameau and Bach, at 1 as many as in
  Couperin's, who wrote the most; a slow tune has more than a quick one. A left hand with a
  line of its own gets some too. 0.5 is a good amount, about a note in seven.
  Pass the whole song as one track. If chords sound with it in another track, pass them as
  `Some(&harmony)`, as for `Galant`.

`Hymn` and `Coloured` take the whole song as one track, too, and the harmony where you
know it.

### Playing

`play_ornaments(track, &signs, scale)` takes each ornament with the place of its
event in the track. A note too short for its ornament stays as written.

| `Ornament` | Played | Shortest note |
|---|---|---|
| `Trill` | above and note in turn for up to half its length, then held | 210 ms |
| `ClosedTrill` | above held, then note and above in turn, at last below and note | 420 ms |
| `Mordent` | note, below, note | 210 ms, on the harp 190 ms |
| `Turn` | above, note, below, note | 350 ms |
| `Cut` | above, note | 135 ms |
| `Strike` | below, note | 135 ms |
| `Roll` | note, above, note, below, note | 135 ms |
| `Shake` | note, above, note, above, then held | 400 ms |
| `ShortShake` | note, above, then held | 190 ms |
| `StrikeUp` | below, note, below, then held | 280 ms |
| `LeanAbove`, `LeanBelow` | above or below for half the note, then the note, softer | 90 ms |
| `PortDeVoix` | below for half the note, at most 500 ms, then note, below, note | 560 ms |
| `Run { notes, parts }` | the note, then `notes` even ones by the scale into the next note of its hand | 70 ms a note of the run |
| `SecondVoice(s)` | with the note one `s` semitones below it | any |
| `RolledChord([s, …])` | up to three notes so far below it, from the lowest up, just before the note | any |
| `FallingChord([s, …])` | the note, then such notes from the highest down | 68 ms a note |

- The flute and the clarinet tongue an ornament once, where they would the note itself,
  and slur the rest; a cut, a strike and a roll they slur to the note before. The cello
  does the same with its bow.
- The cello trills more slowly, 85 ms a note at the least, and leans for half of a dotted
  note too. A `ClosedTrill` there gathers pace and needs a note of 890 ms, a `Trill` or a
  `Mordent` one of 255 ms, a `ShortShake` 260 ms, a `StrikeUp` 385 ms, a `Shake` 510 ms and
  a `Turn` 425 ms.
- The guitar [slurs](instruments/guitar.md#hammer-ons-and-pull-offs) the notes after the
  first, and plucks again where the string has faded: in long trills, for the note held
  after one, and on each short note of a roll. A run it plucks throughout.
- The organ plays them legato, whatever its touch, and every note as loud. Its trills,
  mordents and turns are slower where the note is long enough, up to 125 ms a note, so
  that the pipes speak.
- The harpsichord plays every note as loud as the one written, too. Its closing trills and half trills stay
  quick on a long note.
- A run divides the time up to the next note, a rest before it too, into `parts`; its
  notes are the last ones and the note is held until then. `Run { notes: 3, parts: 8 }`
  on a half note plays three sixteenths before the next note. The last note of
  a hand has none.
- A note leaned on repeats the note before it, where that is a semitone or a tone away on
  that side, whatever the scale.
- They start on the beat and fill the time of the note. Only a rolled chord comes
  up to 66 ms before it; on the first note of a track, where there is no time
  before, the note comes as much later.
- The note above or below is the next of `scale`, which says for each pitch class
  from C to B whether it belongs. `Key::scale` gives that of a key. Without one
  it is guessed from what the track sounds more.
- Second voices and chords make a melody a harmony of `Lead::Equal`. Instruments
  of one note at a time do not play them.
