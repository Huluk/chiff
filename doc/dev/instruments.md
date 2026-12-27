# Notes on the instruments

How each model sounds the way it does: where its code is, how it is built, what it is
fitted to and how it changed. How to use it is on its
[page](../instruments/README.md), how its values were fitted in its recipe under
`tuning/`, what was tried and not kept in [tried and set aside](tried.md).

| Instrument | Model | Built |
|---|---|---|
| [Plain tone](../instruments/plain_tone.md) | `crates/chiff/src/instrument/plain_tone/` | on the additive synthesis of `synth/additive.rs` |
| [Harp](../instruments/harp.md) | `crates/chiff/src/instrument/harp/` | on the plucked and modal strings of `synth/` |
| [Piano](../instruments/piano.md) | `crates/chiff/src/instrument/piano/` | on the soundboard and the ringing strings of `synth/` |
| [Harpsichord](../instruments/harpsichord.md) | `crates/chiff/src/instrument/harpsichord/` | on the modal string of `synth/` |
| [Guitar](../instruments/guitar.md) | `crates/chiff/src/instrument/guitar/` |  |
| [Flute](../instruments/flute.md) | `crates/chiff/src/instrument/flute/` | on the additive tone of `synth/` |
| [Clarinet](../instruments/clarinet.md) | `crates/chiff/src/instrument/clarinet/` | on the additive tone of `synth/` |
| [Cello](../instruments/cello.md) | `crates/chiff/src/instrument/cello/` |  |
| [Organ](../instruments/organ.md) | `crates/chiff/src/instrument/organ/` | on the additive tone of `synth/` |
| [Voice](../instruments/voice.md) | `crates/chiff/src/instrument/voice/` | on the additive tone of `synth/` |
| [Claves](../instruments/claves.md) | `crates/chiff/src/instrument/claves/` | on the hits of `synth/` |
| [Metronome](../instruments/metronome.md) | `crates/chiff/src/instrument/metronome/` | on the hits of `synth/` |

## Harp

### Harp: strings

Each string is one of a recorded harp, plucked at medium strength: 23 of a
concert harp, E1 to F7, and 58 of a folk harp, one for every semitone and each
the mean of two plucks. A note plays the nearest one, tuned to its pitch. Every partial has its own pitch, level, phase and decay, and
most swing in two ways at once, which fall at different speeds and beat. So the
timbre differs a little from string to string, as on a harp, and a note falls
quickly at first and slower after.

Four things are not as recorded:

- each string's partials are drawn half way, in level and decay, to those of its
  neighbours, so that none stands out;
- all strings are equally loud;
- a fundamental lies at most 12 dB below its note 60 ms after the pluck, so
  that low notes are heard at their pitch;
- partials that are gone within some 50 ms, and on a few strings all but the
  fundamental, are turned down where their peak would keep the note quieter than
  others.

A string slips off the fingertip within 12 ms at C3 and below, 6 ms at D4 and
3 ms from A♯4 up.

### Harp: board

The string sets a board ringing, with the resonances of the piano's but without
its noise. Only what the board rings by itself is added, as the recorded strings
hold what it does to their partials. It is gone within 0.9 s and carries on
under strings that a hand stops.

### Harp: rolls

The natural roll is a guess, not a fit: no recording of rolled chords
is at hand to measure. A finger plucks one string after another, 35 ms
apart, slower than a pick sweeps across a guitar's strings, each string
up to 5 ms early or late by its place in the roll so that it does not
sound mechanical. The last of n strings starts (n − 1) × 35 ms after the
first, give or take 5 ms (280 ms for 9 notes). A falling roll is the
rising one mirrored: the same starts in reverse.

Rolls can be long, so leave room for the roll in the chord's length: a
chord too short for it is [`InvalidSpread`](../errors.md#invalidspread).
`Chord::natural_offsets` gives the starts.

### Harp: release

`Sound::Release` is what sounds of a note or a chord let go: the hand stops the
strings, which fall by 20 dB within about 65 ms, all pitches and partials alike,
and the [board](#harp-board) rings out. A chord's strings are stopped at once; one not
yet plucked by then stays silent. In a track each note is
stopped at its written end, so write a string that is to ring on as long as it
rings. Left hands made up by [`chiff::arrange::left_hand`](../arranging.md#left-hand) in
`Broken`, `OpenFifths` and `OpenChords` are written so.

Both harps share the time, 28 ms to 1/e. It is measured on one harp, from C3 up;
lower strings, longer and heavier, are assumed to stop as fast. Left out: the
touch of the hand, and the faint sound that stays in the recordings some 20 dB
down, from the room and the strings still open.

### Harp: seed

No two plucks of a string are alike, and the seed says which one sounds: each
partial is a little stronger or weaker (by 2 to 5 dB, the fundamental by 0.4) and
falls faster or slower (by some 20 %) than the string's on the whole. The
loudness stays. The same seed gives the same pluck, and a release fits the note of
its seed.

In a track each note is plucked anew only with
[`Variation::PerSound`](../tracks.md#variation) (`"variation": "per_sound"`); by default all
have the track's seed, and a pitch repeated sounds alike. The roll's unevenness is
fixed by place, whatever the seed.

### Harp: fitted to

How strings are stopped is measured for both harps on 656 partials in the
recordings of HARPSET (Lucía Mena García, 2026, CC BY 4.0).

The folk harp's strings are measured on Etherealwinds Harp II: Community Edition
(Versilian Studios, CC BY 4.0), the concert harp's on that of the Versilian
Community Sample Library (CC0), by the harp's
[recipe](../../tuning/harp/README.md). How much plucks differ is measured on the
folk harp, two plucks each of 58 strings at two strengths, and taken for both. The board's level and the slip off the
finger are chosen by hand. See [credits](../../CREDITS.md).

## Piano

### Piano: strings

How loud each partial of a note starts and how fast it falls are tables,
over the keyboard and the partial's number, fitted to four grands. Each
partial falls in two parts, a fast one and a softer one that rings on, and
beats a little, as the two or three strings of a key are never quite in
tune.

The hammer strikes at about an eighth of the string: in the bass, every
eighth partial or so is weak.

What key, hammer and action knock is heard at the start of each note: a noise
from 120 Hz to 1.5 kHz, falling by 1/e in 60 ms, 25 dB below the note at C4 and
15 at C6, and in the treble the case, ringing below 500 Hz for about a fifth
of a second, 16 dB below the note at C6 and hardly heard below C5. Both keep
their place below the note at any emphasis.

### Piano: upright

`PianoKind::Upright` has tables of its own for how loud its partials start and
how fast they fall, fitted to three uprights. Against the grand:

- its bass and tenor are duller, by some 3 to 10 dB from the sixth partial up;
  its treble, above C5, is brighter;
- its overtones fall about twice as fast at first, but more of each is left
  in the softer part that rings on;
- its bass strings are about twice as stiff, so their overtones lie sharper;
- its case rings along over the whole keyboard and 2.5 times as long: 72
  resonances from 48 to 480 Hz, the same for every key, swell for some 20 to
  80 ms, the lower the longer, and die away over half a second, 19 dB below
  the note at C4 and 14 at C6. Each key moves them a little differently, each
  seed by about 1 dB;
- the knock of its action is lower and shorter, 80 to 600 Hz, falling by 1/e
  in 20 ms, 24 dB below the note at C4;
- emphasis changes more of its upper partials when struck softly, see below.
  Case and knock keep their place below the note; the harder the strike, the
  sooner the case swells. Its hammer hits more softly, 20 dB below the note at
  an emphasis of 1, and no overtone starts at once.

The hammer's place, the pedal, the dampers and the noise of a release are the
grand's.

### Piano: emphasis

[Emphasis](../articulation.md#emphasis) changes the tone, not the level. At
1 the partials are those of a fortissimo, at −1 those of a pianissimo,
and softer still, against the fundamental:

| Key | near | at 1 | at −1 |
|---|---|---|---|
| C2 | 1 kHz | +8 dB | −29 dB |
| | 2 kHz | +18 dB | −34 dB |
| C4 | 1 kHz | +4 dB | −14 dB |
| | 2 kHz | +13 dB | −29 dB |
| | 4 kHz | +23 dB | −29 dB |
| C6 | 2 kHz | +6 dB | −5 dB |
| | 4 kHz | +13 dB | −10 dB |

The harder the hammer strikes, the sooner it leaves the string and the
sooner the note is there: at 0 and below it swells in over 12 to 24 ms, at 1
its partials above 1.2 kHz sound at once, through the soundboard as the rest
of it.

Above 0 the hammer is heard hitting too: a push as long as it stays on the
string, ringing in the resonances of the soundboard. At 1 it lies 12 dB below
the note in the bass, 9 to 10 dB from C4 up; at 0 there is none.

The upright's own, fitted to three uprights:

| Key | near | at 1 | at −1 |
|---|---|---|---|
| C2 | 1 kHz | +8 dB | −14 dB |
| | 2 kHz | +16 dB | −24 dB |
| C4 | 1 kHz | +4 dB | −8 dB |
| | 2 kHz | +9 dB | −20 dB |
| | 4 kHz | +15 dB | −24 dB |
| C6 | 2 kHz | +4 dB | −5 dB |
| | 4 kHz | +11 dB | −15 dB |

What else the paragraphs above say of the attack, the knock and the hit is the
grand's.

### Piano: pedal

With `PianoPedal::Down` all dampers are raised:

- the note's first partials lose their force more slowly, by a quarter to
  a half;
- the other strings ring along, softly: about 22 dB below the note in the
  bass, 40 dB around C4, 50 dB in the treble, those most that share a
  partial with it.

The note is still let go at its length, where the pedal comes up and all dampers
fall. A caller holds it for as long as the pedal is down, or leaves that to
a track: [`Track::pedal`](../tracks.md#the-pianos-pedal) takes the
times at which it is.

Each note brings the strings that ring along with itself: in a chord they
add up, and a key already held is not taken out.

### Piano: release

`Sound::Release` of a note is what sounds when its key is let go at the
note's length: the damper falls on the strings, which fall by 1/e in 62 ms
at C2, 32 ms at C4 and 18 ms at C6, and the action falls back with a
quiet noise, some 45 dB below the note. It starts from the state of the
strings, the soundboard and the filters at that sample, computed, at the
level of the note: put on the sample after
the held note, it goes on without a step. It lasts 300 ms, whatever the
note's length; below F♯2 longer the lower the note, 360 ms at C2, 406 ms
from C1 down.

With the pedal down it is the pedal that comes up: the other strings are
damped too, each region of the keyboard as fast as its dampers.

Keys above D♯6 have no damper: their strings ring on as if held, for 2 s
at most, fading out over the last second. In a track each note has
its own release ([how notes end](../tracks.md#how-notes-end)).

### Piano: known limits

- The pedal is up or down for a whole note: no half pedal, none pressed or
  lifted while a note sounds, and no noise of its own. No soft pedal.
- The dampers of the bass, which take about 0.1 s to land in the recordings
  of one grand, land at once.
- The knock of the hammer is 6 to 11 dB quieter around 1 kHz in the treble
  than recorded, and 1 to 4 dB below 500 Hz: as loud, its noise sounded like
  a snare drum.
- The upright's pedal and dampers are those of the grand, as only one of its
  recordings has usable releases and none a pedal.

### Piano: seed

The seed varies the knock of the action, a short noise at the start of
the note, a little how the case rings, and the action's noise where a note
is let go; the strings and the soundboard are the same whatever the seed.
Seed 0, the default, depends on the pitch alone; any other seed gives a
knock of its own, so repeated notes of one pitch can knock differently.

### Piano: fitted to

- Levels, decay and emphasis: the Steinway B of the University of Iowa
  Musical Instrument Samples, the Steinway B and the Kawai of the
  Versilian Community Sample Library (CC0) and the Yamaha C5 of the
  Salamander Grand Piano (Alexander Holm, CC BY 3.0).
- The upright: the Meta Piano of Meta Open Sound, the Knight and the Yamaha
  upright of the Versilian Community Sample Library (all CC0).
- The pedal: that library's Steinway B, recorded with it up and down.
- How fast the dampers damp the strings and which keys have one: the
  releases of its Steinway B and Kawai; the noise of the action these and
  its Knight upright.
- The strings' inharmonicity follows a Steinway D (Jaatinen and Pätynen
  2022).

See the recipes of the [grand](../../tuning/piano/README.md) and the
[upright](../../tuning/upright/README.md) and the
[credits](../../CREDITS.md).

### Piano: history

Up to revision 1 the piano was Tontreffer's to the bit, a hammer simulated
on a string. It was 10 to 20 dB duller above 3 kHz than recorded pianos, its
bass fell twice as fast and its treble several times too slowly, and it had
no emphasis. From revision 2 it is chiff's own.

## Harpsichord

### Harpsichord: strings

The strings of each key are plucked by quills at once. Their partials ring as resonators
and drive a soundboard together; the highest partials, the click of the quill, ring at
the full sample rate.

### Harpsichord: release

`Sound::Release` of a note is what sounds when its key is let go at the
note's length: the strings, damped, fall by 1/e in 140 ms at C2, 36 ms at
C4 and 18 ms at C6, and the jacks fall back with a short noise. It starts
from the state of the strings, the soundboard and the filters at that
sample, computed, not searched for in a render, at the level of the note:
put on the sample after the held note, it
goes on without a step. It lasts 400 ms, whatever the note's length;
below B♭2 longer the lower the note, 562 ms at F2, 812 ms from C2 down.
In a track each note has its own ([how notes end](../tracks.md#how-notes-end)).

Known limits: every jack falls back alike, whatever the note's length;
the quill brushing the string on its way back is not modelled. A string
of the lute stop is damped as the others are when its key is let go.

### Harpsichord: fitted to

Where the quills of each stop pluck, stop by stop, to recordings of one
choir alone ([recipe](../../tuning/harpsichord-stops/README.md)):

| Stop | Harpsichords |
|---|---|
| `Back8` | the Flemish, the English and the Italian of the Versilian Community Sample Library (CC0); Thomas Barton, 1709 (University of Edinburgh, CC BY 4.0) |
| `Front8` | Barton's; Luigi Baillon, 1755 (University of Edinburgh, CC BY 4.0) |
| `Choir4` | the Flemish |
| `Lute8` | the English, the same strings with the pads and without |

How two 8′ strings sound together follows Barton's with both drawn: each
partial as strong as the two add up to in power, from the attack on. The
4′ and the lute stop rest on one instrument each, so they are that one's
rather than typical; and the lute stop has strings of its own here, where
most instruments mute one of the 8′ choirs, so it can be drawn with both.

How the partials decay, how the tone swells in
and the thud of key and jack are fitted to the French, Flemish and an
unnamed harpsichord of the same library (CC0). How fast the strings are damped and the
noise of the jacks falling back are fitted to the releases of its
French, unnamed, Italian and English harpsichords (CC0), as the medians
over them; the Flemish one's, recorded from afar, decay with the room. See
[credits](../../CREDITS.md).

## Guitar

### Guitar: strings and body

Each kind has six strings of its own, tuned E2 A2 D3 G3 B3 E4: how stiff
each is, how fast its partials fall, how bright it sounds. A note is
played on the string where it lies lowest on the neck; a chord's from the
highest down, one to a string. Pitches below E2 sound as on a string tuned
down.

The strings ring through the body: its lowest resonances one by one (the
air near 100 Hz and the top near 200 Hz on flat-top and classical, the top
near 170 Hz on the archtop) and many small ones above. They are kept
milder than on a real guitar, where neighbouring notes differ more in
level and tone than a caller would want.

### Guitar: strums

`Direction::Rising` is the down-stroke, from the lowest string;
`Falling` the up-stroke, from the highest.

- **With a pick** the hand speeds up as it sweeps across the strings:
  11.5, 9, 8.5, 8.5 and then 6.5 ms from one string to the next, so the
  sixth string sounds 44 ms after the first. An up-stroke is a fifth
  faster.
- **With the thumb** about 20 ms a string. This is a guess by ear, as no
  recording labelled as a strum with the fingers was at hand.
- **A stronger stroke is a little faster**: by a seventh at a mean
  emphasis of 1, slower by as much at −1.

Leave room for the strum in the chord's length: a chord too short for
it is [`InvalidSpread`](../errors.md#invalidspread).
`Chord::natural_offsets` gives the starts.

### Guitar: emphasis

[Emphasis](../articulation.md#emphasis) changes the tone, not the level: a
gentle pluck (−1) is duller, by 11 dB at 600 Hz and 16 to 20 dB from
1 kHz up, a strong one (1) brighter, by 7 dB at 1 kHz and 16 dB at
6.5 kHz. The faint rustle of the finger follows, 6 dB louder at 1 against
the string and 16 dB softer at −1, and a string plucked gently slips off more
slowly.

### Guitar: attack

The attack is the string's own, with the pick as with the finger, as in
Meta's recordings of both; on the archtop too, whose own recording was not
followed there. The body takes some 10 ms to sound in full: up to 1.5 kHz a
partial starts at 0.4 of its level, above 6 kHz at 0.7. The partials above
1.5 kHz start brighter than they go on, by 5 dB at 5.6 kHz, for some 50 ms.
A pick makes no noise of its own; it is brighter than a finger, by 5 dB at
600 Hz and 8 to 10 dB from 1 kHz up.

### Guitar: note ends

`Sound::Release` is what sounds of a note let go: a hand stops the
string, which falls by 20 dB within about 80 ms, and the body rings out.
The hand itself is barely heard. In a
track of `Style::Strums` the next stroke stops
all strings of the one before.

### Guitar: fitted to

- The flat-top's strings, body, attack and emphasis: Meta Open Sound's
  steel-string guitar (CC0), 375 notes on known strings at three
  strengths.
- The archtop's strings and body: Shinyguitar (Karoryfer Samples, CC0). Its
  fundamentals below 140 Hz are far weaker than chiff's, which are kept so
  that low notes are heard at their pitch. How strings let go is from its
  releases, for all three kinds.
- The classical guitar's strings and attack: Meta Open Sound's nylon-string
  guitar (CC0), its strings' losses also from the guitar of the University
  of Iowa Musical Instrument Samples (free to use without restrictions);
  its body's resonances also from the taps on 63 guitars of Robert Mores'
  archive (CC BY 4.0).
- The pick's strums: GuitarSet (CC BY 4.0), 974 strokes by six players,
  and chords by NoiseCollector (Freesound, CC BY 3.0).
- Emphasis is measured on steel strings and taken over for nylon.

How it was done and how close it comes:
[tuning/guitar](../../tuning/guitar/README.md). The values are fitted to
these recordings; the recordings themselves are not part of chiff. See
[credits](../../CREDITS.md).

### Guitar: history

A swing of a string that has fallen a millionth below the force of its
pluck is left out, and from revision 4 on the body is silent once its
resonances have died away after the last one: the samples are 0 from
there, where before they went on far below anything a sample can hold. A
long note that has died away renders as fast as its start.

## Flute

### Flute: blend

Each kind plays alone where it was recorded best: the bass flute up to
C3, the alto at F♯3, the concert flute from C4 to F♯6 and the piccolo
from C7. Between, the kind below hands over to the next over the six
semitones up to it, their harmonics averaged in dB.

### Flute: vibrato

A note's pitch swings from 300 ms after its start, growing to its full
depth over 300 ms more; a note shorter than 300 ms does not swing. The
whole vibrato, share 1, is as recorded: ±12.5 cents at 4.7 Hz on the
concert flute, ±17 cents at 4.5–4.6 Hz on the bass and alto flute,
±5.6 cents at 5.3 Hz on the piccolo, averaged by share in a blend. A
smaller share swings as much shallower, at the same rate; Tontreffer's
medium and light vibrato are the shares 40/70 and 15/70.

The harmonics swell with the pitch, the higher ones more, and wander
more; the breath swells with it too, by 0.15 dB per cent below 1 kHz up
to 0.53 above 8 kHz. The larger the share, the louder the breath (up to
8 dB at 1, never above 25 dB under the tone) and the more it wanders;
this holds for short notes too.

Every note of a run starts its own vibrato, slurred ones too. A slurred
note is read from its layer past its held attack, so its vibrato is
already running when it is heard: it sets in sooner, by the part of its
layer skipped, and a short slurred note can swing a little.

### Flute: length

A note is blown for the length, then its tone fades out
over 80 ms and its breath over 150 ms
([a note's length](../concepts.md#a-notes-length)). In a run, and in a
track, a note before a rest and the last fade out over 80 ms, tone and
breath alike; the others over 50 ms up to where the next begins. A note before
a slurred one fades instead over the slur's crossfade, 70 to 110 ms by
pitch, which ends after the slurred note starts.

### Flute: runs

Each note of a run speaks as the flute would at its place: a tongued
note quicker than its own attack, a slurred one crossfading from the
note before over 70–110 ms by register, the next setting in before the
one before has gone. A tongued note sounding longer than 550 ms goes on
as a note of the flute's own attack, so a long note sounds the same
however it began.

### Flute: fitted to

The harmonics, attacks, delays of the overtones, vibrato, flutter and
breath of the bass, alto and concert flute are fitted to the University
of Iowa Musical Instrument Samples, the piccolo's harmonics to
good-sounds (CC BY 4.0) and its vibrato depth and rate to VSCO 2
Community Edition (CC0), the attacks of tongued notes and the
crossfades of slurs to the URMP dataset (CC0) and the AMT flute set
(CC BY 4.0); see [credits](../../CREDITS.md).

## Clarinet

### Clarinet: sound

Up to A4 the odd harmonics are strong and the even ones 20–40 dB below,
as in a cylindrical bore; higher up the even ones catch up and fewer
sound. Below D3, the B♭ clarinet's lowest note, a bass clarinet takes
over, alone from G♯2 down, its low notes buzzing up to the seventieth
harmonic. The attack rises (10–90 %) in about 200 ms in the bass,
110–130 ms at D3–B3, 60–100 ms at C4–B5 and 25 ms from C6; the middle partials, from
500 Hz to 2.2 kHz, set in after the fundamental. The breath is steady,
43 dB below the tone from D3 up and 36 dB below it up to G♯2, a little
stronger as the note starts, rising by 8 dB from F6 to A♯6, and only from
below the note up.

### Clarinet: kinds

- **Bass**: up to G♯2 as in the blend. Above, it is some 10 dB brighter
  from 2 kHz up than the B♭ clarinet at the same pitch, speaks sooner
  (10–90 % in about 80 ms at C♯3–A4, 25 ms from G5), and all its upper
  partials set in late, not the middle ones alone.
- **B♭**: the blend's from D3 up; below, its D3 held.

The bass clarinet's slurs are the B♭ clarinet's, changing at A3, where its
clarion register begins; none of its own were recorded. Its breath is 7 dB
louder than the B♭ clarinet's; recorded, by 6 to 14 dB. Both breathe some
7 dB less than recorded, the B♭ clarinet from B4 up as much.

### Clarinet: length

A note is blown for the length, its tone and breath fading
out over 60 ms after it
([a note's length](../concepts.md#a-notes-length)); so is a note of a
run before a rest, and the last. The others fade out over 50 ms up to
where the next begins. A note before a slurred one fades instead over the slur's crossfade,
20 ms below A4 and 50 ms from A4 (on the bass clarinet alone from A3),
which ends after the slurred note starts.

### Clarinet: runs

Each note of a run speaks as the clarinet would at its place: a tongued
note quicker than its own attack, a slurred one crossfading from the
note before, the next setting in before the one before has gone. A
tongued note sounding longer than 550 ms goes on as a note of the
clarinet's own attack, so a long note sounds the same however it began.

### Clarinet: fitted to

The harmonics, attacks, the build-up of the partials and the breath are
fitted to the University of Iowa Musical Instrument Samples, the kinds
alone in [`tuning/clarinet`](../../tuning/clarinet/README.md); the attacks
of tongued notes to TinySOL (CC BY 4.0), the ChoraleBricks chorales
(CC BY 4.0), the URMP dataset (CC0) and VSCO 2 Community Edition (CC0),
the crossfades of slurs to the ChoraleBricks chorales and URMP; see
[credits](../../CREDITS.md).

### Clarinet: history

From revision 3 on the clarinet's breath differs from Tontreffer's in
values, not in code: 7 dB louder on the B♭ clarinet and 14 dB on the bass,
starting 3 dB stronger than it goes on (was 12), and on every note only
from below the note up (was above F6 alone). The kinds alone are chiff's own.

## Cello

### Cello: sound

- **String**: one period of its swing, read over and over at the pitch of the
  moment, by the string the note lies on: C, G, D or A, each up to just below the
  next open one. It starts and rings on duller than it goes on.
- **Bow**: from rest it speaks at once, is at its fullest about a fifth of the
  way and falls from there; where it turns, it swells by some 4 dB over 280 ms.
  It wanders by a few dB, trembles a little all the time and is eased before it turns or leaves; pressed harder,
  it brings out the upper partials more. A string starts a little flat, for some
  40 ms.
- **Wood**: 35 resonances that the string drives through the bridge. As they stay
  where they are while the pitch swings, a vibrato moves every partial's level by
  itself. The wood rings on across the notes of a run.
  Some 200 finer resonances up to 2.6 kHz, drawn at random, ring on after those
  for about a tenth of a second: the body. They are faint up to 200 Hz, where a gap
  between two would swallow a note's fundamental.
- **Changes**: as the bow turns, leaves or catches the string, it slips unevenly
  for some 50 ms, one period unlike the next, which scratches at its own pitch.
  How much, how long and when is each change's own. The string's swing goes on
  from the old note into the new one.
  In a rest of up to 300 ms within a run the bow stays on the string, held lightly
  and brushed, and is back up to 35 ms before the next note: a dip, no silence.
- **Edge**: the partials above 2.8 kHz flare up and fade by themselves, more in
  one note than in another, and most just before the bow turns.
- **Looseness**: from about 1 kHz and the fourth on, each partial comes and
  goes by itself, in a phase of its own; moving as one, they buzz.
- **Squeak**: thin wavering lines near 5.7 and 7.4 kHz, at no multiple of the
  pitch, that come and go.
- **Hair**: noise as the string slips, once a period, through the same wood; more
  as the bow catches the string, and as it turns.

The piano's board has only resonances drawn at random, one like another; the
cello's strongest are its own, measured.

### Cello: fitted to

The strings to the cello of the University of Iowa Musical Instrument Samples,
recorded without a room: what its 228 notes share by harmonic, string by string,
and not by frequency. The wood to the cello of URMP (CC0), 507 notes of four
pieces: what they share by frequency, given those strings. The bow's swell, wander
and turns, the edge, the looseness, the squeak and the hair are set by hand after
the same cellist, the vibrato somewhat wider than there. All of it stands in the
[recipe](../../tuning/cello/README.md), which compares chiff with that cellist. See
[credits](../../CREDITS.md).

## Organ

### Organ: compass

The written keys F1 to C7 (MIDI 29 to 96,
`Organ::COMPASS`), a note's key the one it is played on
([keys](../instruments/organ.md#keys)), else the nearest MIDI note to its pitch on the
A4 = 440 Hz scale: a pitch from key 28.5 up to, not including, key
96.5, about 42.41 Hz to below 2 154.33 Hz (at the two edges, the
rounding of the key decides). A pitch below plays at its own pitch
with F1's data, one above with C7's. The ranks break back: the
Superoctave an octave from C♯5, the Mixture's ranks from C6, C5, G5
and G4; the Quint never does. A rank whose first partial lies at or
above half the sample rate drops out while the others sound; a pitch
at which every drawn rank would (or below 1 Hz) is
[`InvalidPitch`](../errors.md#invalidpitch): from half the rate with
an 8′ stop drawn, else from about a quarter of it with the Octave or a
broken-back Superoctave as the lowest rank, a sixth with the Quint or
the Mixture.
The flue stops' voices are measured from C2 (MIDI 36); below it, F1
to B1 sound with C2's partials. The Trumpet's and the Oboe's have
harmonic rows from F1 (MIDI 29), the rows of 29 to 31 (Trumpet) and
29 to 34 (Oboe) equal. A partial at or above half the sample rate is
left out.

### Organ: keys

A note or a run's step may name the key it is played on, `key`: the
written key pressed, a MIDI note number (`Note::key`, `Step::key`;
`"key"` in JSON). **Unstable**: what it changes may change in any
release until Tontreffer sends it. The key decides what the organ
builder chose by key: the compass's edges (a key below F1 plays with
F1's data, above C7 with C7's), the break-back of the ranks (the
Superoctave from key 73, C♯5, whatever its pitch) and the reeds'
levels, read at the key. Everything else follows the pipe's own pitch:
the pitches of the ranks, their speech, harmonics, flicker and noise,
the chiff, and the seeds. So at A4 = 415 Hz, the key C♯5 breaks the
Superoctave back at about 523 Hz, where a note without a key, read as
the key nearest at 440 (C5), does not. The key and the pitch are not
checked against each other. In a Scala tuning the key is the key
number, whatever pitch it is tuned to. Without a key, a note is read at
the key nearest its pitch at A4 = 440 Hz, fractions included, as
before; so is each note of a `Sound::Chord`, which takes no keys (a
track's chord is played on its written ones). In a run, notes of one pitch and key are one pitch: rendered
once, a repeat of it stops before it.

### Organ: runs

A run is as long as its steps together. Each note is held as the touch
has it: legato into the next note of another pitch, sounding on 80 ms
past where it starts, as a pipe speaks on after its key; before a rest
a legato note is held for its length, and so is the last; detached for
0.8 of its length wherever it stands, at most as long as legato. A note
sounds at most 60 s, so a legato note of the longest length is not held
on into the next. A note held into the next fades out over its last
80 ms, any other over 80 ms after where it stops, at most up to the next. A repeated pitch stops before the repeat by half the length of
the note before, at most the run's unit of value (its most common note
length, within 1 ms) and 1 s, the note sounding at least 50 ms (Dupré).
Where notes overlap, the peak is held to −1 dBFS. `OrganTouch::Articulated`
(weak beats detached) is for the melodies and harmonies of tracks, whose
notes have weights; a run of it is `Unsupported`.

### Organ: seed

The seed varies what changes from one key press to the next: each
rank's waver in level (±2.5 %, about 5 Hz), the noise of the flue
pipes' chiff and the reeds' noise and flicker. Each pipe's detune (1 to
2 cents, a unison 0.25 to 0.5 cents off its partner) and start phase stay
fixed by key and rank. A run draws all its notes from its seed.

### Organ: fitted to

The Principal 8′ (and the ranks voiced as it), the Trumpet 8′ and the
Oboe 8′, the reeds' levels against the Principal and the chiff's puff
are measured on the Piteå School of Music organ sample set (CC BY-SA 2.5
SE); the Gedackt 8′ is pooled from the Versilian Community Sample
Library (CC0) and the Silbermann and Cuntz positives of the
Musikinstrumentenmuseum der Universität Leipzig (CC BY-SA 4.0). The
measured values live in `chiff-organ` alone, which says what using
them asks of a caller (`OrganStops::credits`,
[its credits](../../crates/chiff-organ/CREDITS.md)); `chiff` holds the
model and the stops' layout, ours and MIT.

## Voice

### Voice: sound

The harmonics of the vocal folds' pulse through the formants of the vowel, moving with
the vibrato and wandering, with breath through the same formants.

### Voice: target and singer

Two things set a voice's formants, multiplied with each other:

- **The target** is the vowel: its formants in the man's or the woman's
  table, chosen by the [vowel set](#voice-vowel-sets). It says how A differs
  from E, for everybody of that sex.
- **The singer** is the person: `formant_scale` moves every vowel alike,
  `f2_scale` every F2. Voice types and personas set only these, never a
  vowel, so a singer keeps with either vowel set.

At scale 1 a singer is the average man or woman, and a vowel given by its
formants is sung just as given.

The steps between voice types and the spread of personas compare singers on like
vowels, so they do not depend on the target. How the average man lies to the
fitted tables does: he sings them 0.93 as high, as eight of nine men in VocalSet
were fitted at 0.77 to 0.93 of them, classically trained singers against the
contemporary targets. The classical ones lie about 2.5 % lower on average, so
some of the 0.93 may be theirs, and a man sung with `VowelSet::Classical` may
come out that much too low.

### Voice: voice types

`VoiceType::Bass.singer()` is a singer of a type: `Singer::male()` or
`Singer::female()` with the type's formants, from which `persona(seed)`
draws people of that type.
`VoiceType::range()` is where the type is comfortable, a guide to who
sings what: its singers are made for the whole compass of a man or a
woman.

| Type | Formants | Range |
|---|---|---|
| `Bass` | 0.97 | C2 to E4 (36 to 64) |
| `Baritone` | 1, `Singer::male()` | G2 to G4 (43 to 67) |
| `Tenor` | 1.03 | C3 to C5 (48 to 72) |
| `Alto` | 0.965 | F3 to F5 (53 to 77) |
| `Mezzo` | 0.98 | A3 to A5 (57 to 81) |
| `Soprano` | 1, `Singer::female()` | C4 to C6 (60 to 84) |

- **Measured:** the step from bass to tenor (7 %) and from alto to soprano
  (3.5 %), rounded from what the sections of the Choral Singing Dataset
  differ by on like vowels and pitches, Cantoría's quartet and singers of
  VocalSet. The recordings agree on the direction, less on the size (bass
  to tenor 1 to 12 %).
- **By convention:** baritone and mezzo in between, and the ranges.
- **Overlap:** personas spread around each middle as far as around a
  man's or a woman's, so some tenors are darker than some basses.
- **Seeds:** one seed draws alike for the types of one sex. Singers who
  sing together need seeds of their own.

### Voice: personas

`Singer::persona(seed)` draws somebody else with the same kind of voice,
the same for the same seed; a man and a woman of one seed are drawn apart.
Setters called before it move the middle it
draws around, setters after it have the last word:
`Singer::female().persona(3).breath(1.2)`. A vibrato set before it is
varied by as much for its size: at half the depth personas differ by half as
many cents, and at depth 0 they all sing straight. A seed has no voice type of its
own: the [type](#voice-voice-types) is the caller's,
`VoiceType::Tenor.singer().persona(7)`.

Without a persona a singer is their middle.

| Field | Man, standard deviation | Woman, standard deviation |
|---|---|---|
| `formant_scale` | 0.065 | 0.045 |
| `f2_scale` | 0.04 | none |
| share of a period in which the folds close | 0.045, around 0.13 | 0.03, around 0.29 |
| `tilt_db` | 1.5 dB | 1 dB |
| the fundamental alone | 2.5 dB | 1.5 dB |
| `vibrato_rate` | 5.5 ± 0.5 Hz, 4.8 to 6.5 | the same |
| `vibrato_depth` | 85 ± 28 cents, 30 to 140 | the same |

Where a man's formants come out above the singer's, his F2 scale is lowered by
the square root of the excess, by ear. Each value is drawn by itself, nearly
normally, at most two standard deviations off and in its box (again where it
falls outside), so no singer recorded is rebuilt. The spreads are at most those
between the singers of VocalSet, less the scatter within one, a man's tilt and
fundamental narrower, as further off he sounded like none of them: few singers,
so their middle is surer than their ends. The breath, in which they could not be
told apart, and the attack stay as they are.

### Voice: phones

A `Phone` is what the voice holds: `Phone::Vowel(vowel)` or
`Phone::Hum`; consonants may follow. A vowel is one of `Vowel::A`,
`E`, `I`, `O`, `U`, sung in the voice's vowel set, or the caller's
own by its formants, `Vowel::Formants(VowelFormants::new(f1, f2))`,
in Hz before the singer's scales, with `.f3(hz)` optional: without it,
F3 is taken from the singer's five vowels in the vowel set by how near
their F1 and F2 lie. F4 and above are the fitted voice's.

Every phone is judged as this singer sings it, after the singer's
formant and F2 scales. Formants given outside 50 Hz to 10 kHz, or F1, F2
and F3 that do not rise by more than the ±3 % they wander by as sung, are
refused when rendering ([`InvalidVowel`](../errors.md#invalidvowel)):
the pair of singer and vowel is refused, not the singer. The check comes
before F1 is raised to follow a high note, so a vowel let through can
still end with F1 above F2 on high notes.

The hum closes the lips and lets the sound out through the nose, on the
formants of U: an antiformant takes out the middle (Fujimura 1962), the
harmonics darker, setting in within 20 ms and swelling over 80 ms.

### Voice: vowel sets

`VowelSet::Classical` sings the five vowels with formants fitted to
classically trained singers; `VowelSet::Contemporary`, the default,
halfway, in log frequency, between those first fitted and the classical
ones. A vowel by its formants takes only its F3 from the set, where none
is given.

### Voice: vibrato

The vibrato swings by `vibrato` × `Singer::vibrato_depth` cents each way (±85
cents at the defaults; Tontreffer's light, medium and strong vibrato are 15, 40
and 70 cents), at the singer's `vibrato_rate`. Seed 0 keeps the rate exactly;
another seed moves it by up to ±0.3 Hz, and it starts anywhere in its cycle, so
that voices that start together do not swing in step. Alone, such a seed also
swings up to 0.35 of the depth deeper or shallower, 140 cents at most. It sets
in with the onset, within 100 ms, and deepens over one cycle; the harmonics
slide along the formants as it swings. A share outside 0 to 1, or NaN, is
refused ([`InvalidVibrato`](../errors.md#invalidvibrato)).

### Voice: onset

A note starts as trained singers start one, sliding onto its pitch from
a little above or below, none on a note shorter than 150 ms, smaller
below 800 ms, so the mean pitch over the note (at most its first
800 ms) moves by at most 1 cent. `approach_for(length)` sizes the
approach as for a note `length` long, so a longer note starts as a
shorter one does; `Micros(0)` starts on the pitch; a negative length is
refused ([`InvalidApproach`](../errors.md#invalidapproach)).

### Voice: runs

A run is sung as legato lines, as in Tontreffer: a note of another pitch, joined
by `Join::Auto` or `Join::Slur`, is glided to along a raised cosine over 80 ms,
from 20 ms before its start to 60 ms after, each note at its own level. Each
step may carry its own phone (`Step::sung`, `StepNote::phone`), which glides
with the pitch; a step without one sings the voice's. A line fades out over
80 ms: after its last note before a rest and at the run's end, up to the next
note before a repeated pitch or a note started anew; after a rest and on a note started anew
(`Join::Onset(Onset::Natural)`), a line starts as a note does, approaching its
pitch. A repeated pitch starts a line without the approach, the note before
ending 50 ms early (a quarter of it where it is at most 100 ms long). Each line
comes at note loudness, the run's peak at most 0.89; among others the 50 ms of
the room are added after its release ([blend](#voice-blend);
[articulation](../articulation.md)). The approach of a line is sized for its
first note, or as `approach_for` says.

For now a line is not hummed and sung at once: `Phone::Hum` on a step,
and a vowel on a step of a voice that hums, are
[`Unsupported { .., Phone }`](../errors.md#unsupported).
`Instrument::supports(Capability::Phone)` is true for the voice all the
same.

### Voice: blend

Who sings which note of a choir, and the mix, are the caller's; each
voice is a sound of its own. Voices that sing together keep apart, so
harmonics they share beat rather than cancel:

- `VoiceBlend::Alone`, the default: by itself.
- `VoiceBlend::Lead`: the voice others are measured against, on its
  pitch, its approach as alone.
- `VoiceBlend::Among`: up to ±8 cents off its pitch, drawn from the
  seed (seed 0 sings on it), its approach 0.6 of alone.

`Lead` and `Among` swing 0.6 times as deep, but never more than half
the singer's depth, and hear the voice through six early reflections of
its own, drawn from the seed: 8 to 50 ms late, 6 to 16 dB quieter the
later they come, some inverted, dulled above 5 kHz. A room that would take
more than 6 dB off the fundamental of a note (of any note of a run) is
drawn anew, up to 64 times, then the best of them is kept: else a voice
could lose its pitch. The room rings 50 ms
past the length of a note or a run (not of a run of rests only), so its
samples are 50 ms longer. In a run every line is blended alike. The
values are Tontreffer's, chosen by ear.

### Voice: seed

Seed 0 is the voice alone. Any other seed sings another take: it starts
up to 40 ms late (the note still let go at its length; a take that
starts later than the note is long gives silence of the note's length,
50 ms longer among others),
swings at a rate, from a point of the cycle and, alone, to a depth of its
own, and draws every random course anew: drift,
jitter, shimmer, flutter, the formants' wandering, the breath, the
onset, and among others how far off its pitch it sings and its room.
A run sings every line from its seed, so each starts late by the same
take. The same voice, pitch, length and seed sound the same, sample for
sample ([seeds and determinism](../concepts.md#seeds-and-determinism)).
Give each voice of a choir a seed of its own (Tontreffer seeds
each by its pitch), so each starts, swings and lies off its pitch
otherwise.

### Voice: limits

- **Length parity**: a note's release can come out up to 2 samples
  shorter than 100 ms, as every even rate from 32 kHz renders at half the
  rate, and a seed other than 0 starts late; the note is let go at its
  length to the sample.
- **Highest pitch**: below 6 kHz, and below 0.45 of the rate it renders
  at (3 600 Hz at 8 kHz; half the sample rate for even rates from
  32 kHz); any other, or below 1 Hz, is
  [`InvalidPitch`](../errors.md#invalidpitch).
- **Highest harmonic**: 6.5 kHz; real singers reach further.
- No consonants yet, no hum on a run's step, no casting of a choir.

### Voice: fitted to

The man's voice is fitted in Tontreffer to sung long tones, arpeggios and scales
of eleven men in VocalSet (C3–F4), the woman's to nine women (C4–F5), both
refitted over VocalSet, the Choral Singing Dataset and Cantoría; their high
notes to the straight long tones of seven of each; the bandwidths,
how the voice wavers and how far personas differ to the straight long tones, the
vibrato to the scales and arpeggios, of the same fourteen (the spread of
personas also to three singers more); the voice types' formants to the sections
of the Choral Singing Dataset, checked against Cantoría and the same fourteen;
their classical vowels to classically trained singers in VocalSet and KUG-VQS;
the sung onset's approach to VocalSet; the glides of a run to Annotated-VocalSet
and vocadito. The hum's antiformant follows Fujimura (1962). Every value is
fitted to a group of singers, none to one alone; the recordings are not part of
chiff. See [credits](../../CREDITS.md).

### Voice: history

From revision 2 on the voice differs from Tontreffer's in values, from
revision 4 on also in code:
F1 to F4 0.6 as wide, harmonics that waver more (9 % for a man, 12 % for a
woman, was 4 %), more drift (11 cents, was 4), less shimmer (3.5 % and 1.2 %,
was 6 %), a woman's jitter and shimmer no longer lower at high notes, a vibrato
that hardly brightens (n ^ 0.05, was 0.2) and is of another depth in each take
and starts elsewhere in its cycle. From revision 3 on the man's formants are
0.93 as high, and the vibrato swings 85 cents (was 70) at a rate the seed moves
by 0.3 Hz (was 5.2 to 6.2 Hz). From revision 4 on a room that takes too much
of the fundamental is drawn anew ([blend](../instruments/voice.md#blend)). From revision 5 on a
single note drifts around its own pitch from 1.6 s on; before, all of it
stayed as far off as it had drifted over its first 0.8 s. Revision 6 draws
some personas otherwise, about three in ten, mostly in one trait. Revision 7
has another random generator: each seed's take is another, and each persona
is somebody else ([personas](../instruments/voice.md#what-a-seed-promises)).
Revision 9 is computed faster: its level is worked out from its harmonics,
no longer measured, and it sounds the same; the personas stayed who they were.

## Claves

### Claves: sound

Five damped partials from 1.8 to 4.7 kHz, a short noise of
the sticks from 2.5 to 7 kHz and three early reflections 7 to 23 ms
late. The accented hit is 5 dB louder, its partials from the octave
up and its noise 3 dB stronger. At a low sample rate the partials at
or above 0.45 of it are left out, and the noise's band is cut there.

### Claves: fitted to

The partials and the noise's band and decay are fitted to a hit of the
claves of the Versilian Community Sample Library (CC0); the noise's
level, the accent and the reflections are set by ear. See
[credits](../../CREDITS.md).

## Metronome

One partial at 1.6 kHz decaying to 1/e every 4 ms, started
at the phase that leaves it without DC; no noise, no room. The
accented click is a major third higher (2 kHz) and 3 dB louder.
