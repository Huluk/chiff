# Voice: how it works

- **Use it:** [voice](../../instruments/voice.md)
- **Code:** `crates/chiff/src/instrument/voice/`, on the additive tone of `synth/`
- **Recipe:** [voice](../../../tuning/voice/README.md): the recordings, the fit and how close it comes

## Sound

The harmonics of the vocal folds' pulse through the formants of the vowel, moving with
the vibrato and wandering, with breath through the same formants.

## Target and singer

Two things set a voice's formants, multiplied with each other:

- **The target** is the vowel: its formants in the man's or the woman's
  table, chosen by the [vowel set](#vowel-sets). It says how A differs
  from E, for everybody of that sex.
- **The singer** is the person: `formant_scale` moves every vowel alike,
  `f2_scale` every F2. Voice types and personas set only these, never a
  vowel, so a singer keeps with either vowel set.

At scale 1 a singer is the average man or woman, and a vowel given by its
formants is sung just as given.

The average man sings the fitted tables 0.93 as high
([why](../../../tuning/voice/README.md#types-and-personas)).

## Voice types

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

- **Baritone and mezzo** lie in between, by convention, as do the ranges.
- **Overlap:** personas spread around each middle as far as around a
  man's or a woman's, so some tenors are darker than some basses.
- **Seeds:** one seed draws alike for the types of one sex. Singers who
  sing together need seeds of their own.

## Personas

`Singer::persona(seed)` draws somebody else with the same kind of voice,
the same for the same seed; a man and a woman of one seed are drawn apart.
Setters called before it move the middle it
draws around, setters after it have the last word:
`Singer::female().persona(3).breath(1.2)`. A vibrato set before it is
varied by as much for its size: at half the depth personas differ by half as
many cents, and at depth 0 they all sing straight. A seed has no voice type of its
own: the [type](#voice-types) is the caller's,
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
falls outside), so no singer recorded is rebuilt. The breath and the attack
stay as they are.

## Phones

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
refused when rendering ([`InvalidVowel`](../../errors.md#invalidvowel)):
the pair of singer and vowel is refused, not the singer. The check comes
before F1 is raised to follow a high note, so a vowel let through can
still end with F1 above F2 on high notes.

The hum closes the lips and lets the sound out through the nose, on the
formants of U: an antiformant takes out the middle (Fujimura 1962), the
harmonics darker, setting in within 20 ms and swelling over 80 ms.

## Vowel sets

`VowelSet::Classical` sings the five vowels with formants fitted to
classically trained singers; `VowelSet::Contemporary`, the default,
halfway, in log frequency, between those first fitted and the classical
ones. A vowel by its formants takes only its F3 from the set, where none
is given.

## Vibrato

The vibrato swings by `vibrato` × `Singer::vibrato_depth` cents each way (±85
cents at the defaults; Tontreffer's light, medium and strong vibrato are 15, 40
and 70 cents), at the singer's `vibrato_rate`. Seed 0 keeps the rate exactly;
another seed moves it by up to ±0.3 Hz, and it starts anywhere in its cycle, so
that voices that start together do not swing in step. Alone, such a seed also
swings up to 0.35 of the depth deeper or shallower, 140 cents at most. It sets
in with the onset, within 100 ms, and deepens over one cycle; the harmonics
slide along the formants as it swings. A share outside 0 to 1, or NaN, is
refused ([`InvalidVibrato`](../../errors.md#errors-of-a-sound)).

## Onset

A note starts as trained singers start one, sliding onto its pitch from
a little above or below, none on a note shorter than 150 ms, smaller
below 800 ms, so the mean pitch over the note (at most its first
800 ms) moves by at most 1 cent. `approach_for(length)` sizes the
approach as for a note `length` long, so a longer note starts as a
shorter one does; `Micros(0)` starts on the pitch; a negative length is
refused ([`InvalidApproach`](../../errors.md#errors-of-a-sound)).

## Lines

A melody is sung as legato lines, as in Tontreffer: a note of another pitch, joined
by `Join::Auto` or `Join::Slur`, is glided to along a raised cosine over 80 ms,
from 40 ms before its start to 40 ms after, each note at its own level. Each
note may carry its own phone (`TrackNote::phone`), which glides
with the pitch; a note without one sings the voice's.
After a rest and on a note started anew
(`Join::Onset(Onset::Natural)`), a line starts as a note does, approaching its
pitch.

**The end of a line**, before a rest and at the melody's end, dies away over 400 ms, half of
it after its last note's length. The singer lets go 150 ms before that, as singers ease off
before they stop:

- the sound gets duller: a low pass at 700 Hz is blended in until 0.6 of the 400 ms have gone,
- the vibrato calms down from 400 ms before and is at rest halfway through the 400 ms; Lars chose
  this by ear over one that still swung as the line ended (2 January 2027),
- the breath grows by 18 dB against the voice until the end, as the folds part.

In a rest shorter than some 0.3 s it takes less, a
quarter of the rest left silent, and it never takes more than half of the last note
(`dying_away` in `voice/run.rs`). [How that compares with
singers](../../../tuning/voice/README.md#the-end-of-a-line) is in the recipe. Until 2 January
2027 a line faded out within 80 ms, which sounded cut off to Lars, and 300 ms at full
effort to the end sounded forced. A line still fades out within 80 ms up to a note started
anew without a rest, and with `NoteEnd::Fade`.

**A repeated pitch** is sung on in the same line, 6 dB softer for a moment before the new note:
40 ms down to 15 ms before it and 45 ms up, all in proportion shorter where one of
the two notes lasts less than 200 ms (`plan/melody.rs`). The times are by judgement (Claude,
1 January 2027), the depth is Lars's choice by ear from 6, 12 and 20 dB (2 January 2027). Until then the voice broke off there, and a silence of some 90 ms within a
vowel sounded broken to Lars.

Only a repeat started anew (`Join::Onset(Onset::Natural)`), or one with which the line would last over
60 s, still starts a line, without the approach, the note before ending 50 ms early. Where one of the two lasts less than 400 ms these 50 ms, the fade
before them and the time the repeat takes to set in are shorter in its proportion
(`REPEATS_WHOLE`, by judgement). At full length they took most of a note of 125 ms, which
came out up to 21 dB softer than the notes around it.

Each line
comes at note loudness, its peak at most 0.89; among others the 50 ms of
the room are added after its release ([blend](#blend);
[articulation](../../articulation.md)). The approach of a line is sized for its
first note, or as `approach_for` says.

For now a line is not hummed and sung at once: `Phone::Hum` on a note of a melody,
and a vowel on one of a voice that hums, are
[`Unsupported { .., Phone }`](../../errors.md#unsupported).
`Instrument::supports(Capability::Phone)` is true for the voice all the
same.

## Blend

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
more than 6 dB off the fundamental of a note (of any note of a line) is
drawn anew, up to 64 times, then the best of them is kept: else a voice
could lose its pitch. The room rings 50 ms
past the length of a note or a line, so its
samples are 50 ms longer. Every line of a melody is blended alike. The
values are Tontreffer's, chosen by ear.

## Seed

Seed 0 is the voice alone. Any other seed sings another take: it starts
up to 40 ms late (the note still let go at its length; a take that
starts later than the note is long gives silence of the note's length,
50 ms longer among others),
swings at a rate, from a point of the cycle and, alone, to a depth of its
own, and draws every random course anew: drift,
jitter, shimmer, flutter, the formants' wandering, the breath, the
onset, and among others how far off its pitch it sings and its room.
A line is sung from its first note's seed, so all lines of a track start late by the same
take, but with `Variation::PerSound`. The same voice, pitch, length and seed sound the same, sample for
sample ([seeds and determinism](../../concepts.md#seeds-and-determinism)).
Give each voice of a choir a seed of its own (Tontreffer seeds
each by its pitch), so each starts, swings and lies off its pitch
otherwise.

## Limits

- **Length parity**: a note's release can come out up to 2 samples
  shorter than 100 ms, as every even rate from 32 kHz renders at half the
  rate, and a seed other than 0 starts late; the note is let go at its
  length to the sample.
- **Highest pitch**: below 6 kHz, and below 0.45 of the rate it renders
  at (3 600 Hz at 8 kHz; half the sample rate for even rates from
  32 kHz); any other, or below 1 Hz, is
  [`InvalidPitch`](../../errors.md#errors-of-a-sound).
- **Highest harmonic**: 6.5 kHz; real singers reach further.
- No consonants yet, no hum within a melody, no casting of a choir.

## History

From revision 2 on the voice differs from Tontreffer's in values, from
revision 4 on also in code:
F1 to F4 0.6 as wide, harmonics that waver more (9 % for a man, 12 % for a
woman, was 4 %), more drift (11 cents, was 4), less shimmer (3.5 % and 1.2 %,
was 6 %), a woman's jitter and shimmer no longer lower at high notes, a vibrato
that hardly brightens (n ^ 0.05, was 0.2) and is of another depth in each take
and starts elsewhere in its cycle. From revision 3 on the man's formants are
0.93 as high, and the vibrato swings 85 cents (was 70) at a rate the seed moves
by 0.3 Hz (was 5.2 to 6.2 Hz). From revision 4 on a room that takes too much
of the fundamental is drawn anew ([blend](../../instruments/voice.md#blend)). From revision 5 on a
single note drifts around its own pitch from 1.6 s on; before, all of it
stayed as far off as it had drifted over its first 0.8 s. Revision 6 draws
some personas otherwise, about three in ten, mostly in one trait. Revision 7
has another random generator: each seed's take is another, and each persona
is somebody else ([personas](../../instruments/voice.md#what-a-seed-promises)).
Revision 9 is computed faster: its level is worked out from its harmonics,
no longer measured, and it sounds the same; the personas stayed who they were.
From revision 11 on a [line](#lines) dies away over 400 ms at its end and sings on through a repeated
pitch. Notes alone and the personas stayed as they were.
