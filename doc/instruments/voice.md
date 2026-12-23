# Voice

`Instrument::Voice`: a singing voice, a `Singer` singing a `Phone` (a
vowel or the hum), at note loudness: the harmonics of the vocal folds'
pulse through the formants of the vowel, moving with the vibrato and
wandering, with breath through the same formants. Model:
`crates/chiff/src/instrument/voice/`, on the additive tone of `synth/`.

**Unstable**: the voice is still being tuned, and its interface will grow
(more of what sets singers apart). Its options and its sound may change
in any release; `revision(InstrumentKind::Voice)` rises with its sound
([seeds and determinism](../concepts.md#seeds-and-determinism)).

- **Plays**: notes and runs, sung as legato lines, slurred or started
  anew ([runs](#runs)). No chords, no hits, no tongued onsets
  ([`Unsupported`](../errors.md#unsupported)).
- **Options**: `Voice::new(singer)` takes the [singer](#singer); the
  setters set `phone`, the [phone](#phones) sung (`Vowel::A` by
  default); `vowel_set`, the formants of the five vowels
  ([vowel sets](#vowel-sets), `VowelSet::Contemporary` by default);
  `vibrato`, the share of the singer's vibrato depth, from 0, straight,
  to 1, the default ([vibrato](#vibrato)); `blend`, how the voice sings
  among others ([blend](#blend), `VoiceBlend::Alone` by default);
  `approach_for`, the length the approach onto the pitch is sized for
  ([onset](#onset)); `preview`, switches for what the voice is trying
  out ([preview](#preview)).
- **Compass**: the singer's, `Singer::compass()`, as MIDI note numbers
  (60 is C4, 69 is A4 = 440 Hz): a man's C1 to F6 (24 to 89), a woman's
  F2 to F6 (41 to 89), a pitch's key the nearest MIDI note on the
  A4 = 440 Hz scale (so from 31.7722 Hz for a man's C1, 84.8216 Hz for a
  woman's F2, up to, not including, 1 437.8456 Hz; at the edges the
  rounding of the key decides), and below half the sample rate. Any other pitch is
  [`InvalidPitch`](../errors.md#invalidpitch). A person's own range,
  narrower, is the caller's to keep.
- **Length**: a note ends at its length, faded out over the last 100 ms
  of it ([a note's length](../concepts.md#a-notes-length)); it can come
  out up to 2 samples short ([limits](#limits)). Among others its room
  rings 50 ms past the length ([blend](#blend)).

## Singer

`Singer::male()` and `Singer::female()` are the two voices fitted to
groups of singers ([fitted to](#fitted-to)); the setters move a singer
from there. Each field has a box the voice is tested over; a value
outside it is refused when rendering
([`InvalidSinger`](../errors.md#invalidsinger), naming the first such
field).

| Field | What it sets | Default | Box |
|---|---|---|---|
| `formant_scale` | factor on every formant: below 1 for a longer vocal tract | 1 | 0.8 to 1.25 |
| `f2_scale` | factor on F2 on top of it: the tongue front or back | 1 | 0.7 to 1.2 |
| `closing` | share of a period in which the folds close; softer, the fundamental stands out more | 0.13 (man), 0.29 (woman) | 0.05 to 0.375 |
| `tilt_db` | dB the harmonics fall off more per octave of harmonic number | 0 | −12 to 12 |
| `h1_boost_db` | dB on the fundamental alone | 0 | −12 to 12 |
| `breath` | factor on the fitted breath | 1 | 0 to 3 |
| `vibrato_rate` | the vibrato's rate in Hz, moved by up to ±0.3 Hz with a seed other than 0 ([vibrato](#vibrato)); `None`: the take's | `None` | 3 to 8 Hz |
| `vibrato_depth` | how far the vibrato swings each way at its full share, in cents | 70 | 0 to 140 |
| `attack` | how long a note takes to set in | 60 ms | 5 to 300 ms |

### Target and singer

Two things set a voice's formants, multiplied with each other:

- **The target** is the vowel: its formants in the man's or the woman's
  table, chosen by the [vowel set](#vowel-sets). It says how A differs
  from E, for everybody of that sex.
- **The singer** is the person: `formant_scale` moves every vowel alike,
  `f2_scale` every F2. Voice types, personas and `typical()` set only
  these, never a vowel, so a singer keeps with either vowel set.

The steps between voice types and the spread of personas compare singers
on like vowels, so they do not depend on the target. The man's middle of
0.93 does: it was fitted to classically trained singers against the
contemporary targets. The classical ones lie about 2.5 % lower on average,
so some of the 0.93 may be theirs, and a man sung with
`VowelSet::Classical` may come out that much too low.

### Voice types

`VoiceType::Bass.singer()` is a singer of a type: `Singer::male()` or
`Singer::female()` with the type's formants, from which `persona(seed)`
draws people of that type and `typical()` gives their middle.
`VoiceType::range()` is where the type is comfortable, a guide to who
sings what: its singers sing the whole compass of a man or a woman.

| Type | Formants of its middle | Range |
|---|---|---|
| `Bass` | 0.90 | C2 to E4 (36 to 64) |
| `Baritone` | 0.93, `Singer::male()` | G2 to G4 (43 to 67) |
| `Tenor` | 0.96 | C3 to C5 (48 to 72) |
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

### Personas

`Singer::persona(seed)` draws somebody else with the same kind of voice,
the same for the same seed; a man and a woman of one seed are drawn apart.
Setters called before it move the middle it
draws around (not the vibrato's), setters after it have the last word:
`Singer::female().persona(3).breath(1.2)`. A seed has no voice type of its
own: the [type](#voice-types) is the caller's,
`VoiceType::Tenor.singer().persona(7)`.

`Singer::typical()` is their middle: a man's formants at 0.93 of the
singer's, a vibrato of 5.5 Hz and 85 cents. Take one or the other: a
persona of a typical man has his formants lowered twice.

| Field | Man, standard deviation | Woman, standard deviation |
|---|---|---|
| `formant_scale` | 0.06, around 0.93 of it | 0.045 |
| `f2_scale` | 0.04 | none |
| `closing` | 0.045 | 0.03 |
| `tilt_db` | 1.5 dB | 1 dB |
| `h1_boost_db` | 2.5 dB | 1.5 dB |
| `vibrato_rate` | 5.5 ± 0.5 Hz, 4.8 to 6.5 | the same |
| `vibrato_depth` | 85 ± 28 cents, 30 to 140 | the same |

A man's formants are drawn around 0.93 of the singer's, as eight of nine
men in VocalSet were fitted at 0.77 to 0.93; where they come out higher,
his F2 scale is lowered by the square root of the excess, by ear. Each value is drawn by itself, nearly normally, at most two standard deviations off and
in its box (again where it falls outside), so no singer recorded is rebuilt. The spreads are at most
those between the singers of VocalSet, less the scatter within one, a
man's tilt and H1 boost narrower, as further off he sounded like none
of them: few singers, so their middle is surer than their ends. The
breath, in which they could not be told apart, and the attack stay as
they are.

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
refused when rendering ([`InvalidVowel`](../errors.md#invalidvowel)):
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

The vibrato swings by `vibrato` × `Singer::vibrato_depth` cents each
way (±70 cents at the defaults; Tontreffer's light and medium vibrato
are the shares 15/70 and 40/70), at the singer's `vibrato_rate` or the
take's: 5.5 Hz for seed 0, 5.2 to 6.2 Hz drawn by the other seeds. A
`vibrato_rate` set is kept exactly for seed 0; with another seed it is
moved by up to ±0.3 Hz, by where the take's rate lies in 5.2 to 6.2 Hz,
and it starts anywhere in its cycle, so that voices that start together
do not swing in step. Alone, such a seed
also swings up to 0.35 of the depth deeper or shallower, 140 cents at
most. It sets in with the onset, within 100 ms, and deepens over one
cycle; the harmonics slide along the formants as it swings. A share outside 0 to 1,
or NaN, is refused ([`InvalidVibrato`](../errors.md#invalidvibrato)).

## Onset

A note starts as trained singers start one, sliding onto its pitch from
a little above or below, none on a note shorter than 150 ms, smaller
below 800 ms, so the mean pitch over the note (at most its first
800 ms) moves by at most 1 cent. `approach_for(length)` sizes the
approach as for a note `length` long, so a longer note starts as a
shorter one does; `Micros(0)` starts on the pitch; a negative length is
refused ([`InvalidApproach`](../errors.md#invalidapproach)).

## Runs

A run is sung as legato lines, as in Tontreffer: a note of another
pitch, joined by `Join::Auto` or `Join::Slur`, is glided to along a
raised cosine over 80 ms, from 20 ms before its start to 60 ms after,
each note at its own level. Each step may carry its own phone
(`Step::sung`, `StepNote::phone`), which glides with the pitch; a
step without one sings the voice's. Every line is faded out over its last 80 ms, wherever it ends: at a
rest, before a repeated pitch or a note started anew, at the run's end;
after a rest and on a note started anew
(`Join::Onset(Onset::Natural)`), a line starts as a note does,
approaching its pitch. A repeated pitch starts a line without the
approach, the note before ending 50 ms early (a quarter of it where it
is at most 100 ms long). Each line comes at note loudness, the run's
peak at most 0.89; the run ends at its length exactly, with the
50 ms of the room added among others ([blend](#blend);
[articulation](../articulation.md)). The approach of a line is sized for
its first note, or as `approach_for` says.

For now a line is not hummed and sung at once: `Phone::Hum` on a step,
and a vowel on a step of a voice that hums, are
[`Unsupported { .., Phone }`](../errors.md#unsupported).
`Instrument::supports(Capability::Phone)` is true for the voice all the
same.

## Tracks

[The planner](../planner.md) takes a voice in `Style::Single` and
`Style::Melody`: one singer a track, each legato line one clip, the
melody bit for bit the run of the same notes below its peak limit.
`TrackNote::phone` is a step's phone.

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
later they come, some inverted, dulled above 5 kHz. The room rings 50 ms
past the length of a note or a run (not of a run of rests only), so its
samples are 50 ms longer. In a run every line is blended alike. The
values are Tontreffer's, chosen by ear.

## Preview

`VoicePreview` holds switches for what the voice is trying out, each
off by default; each changes the sound, and how may change in any
release. A switch the voice takes on for good becomes a deprecated field
that does nothing.

- `high_band`: the harmonics above 4 kHz as fitted, up to 10 kHz or
  1 kHz below the rendering's Nyquist frequency, whichever is lower, but
  never below 6.5 kHz (below a rendering rate of 13 kHz the partials
  above Nyquist are left out all the same); without it, none above
  6.5 kHz. For the five vowels; the hum and a vowel by its formants
  sing without it, and so does a whole line that mixes a vowel by its
  formants with named vowels.

## Seed

Seed 0 is the voice alone. Any other seed sings another take: it starts
up to 40 ms late (the note still ending at its length; a take that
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

## Errors

In the order they are checked ([order of checks](../errors.md#order-of-checks)):
a chord or a hit is `Unsupported`; then the vibrato
(`InvalidVibrato`), the singer (`InvalidSinger`), the voice's phone
(`InvalidVowel`, `at: None`), `approach_for` (`InvalidApproach`);
then a note's tongued onset (`Unsupported { .., Tongued }`), its pitch
and length, or each step's phone in a run (`Unsupported { .., Phone }`,
`InvalidVowel` with `at`) before the run's steps. In the C interface:
`CHIFF_ERROR_INVALID_SINGER` (18), `CHIFF_ERROR_INVALID_VOWEL` (19),
`CHIFF_ERROR_INVALID_APPROACH` (20) ([C interface](../c-interface.md)).

## Limits

- **Length parity**: a note can come out up to 2 samples shorter than its
  length, as in Tontreffer: every even rate from 32 kHz renders at half
  the rate and loses 1 sample where the count at the full rate is odd,
  and a seed other than 0 can lose 1 more to the take's late start
  (600 ms at 44.1 kHz with a nonzero seed: 26 458 samples, not 26 460).
  A run ends at its length exactly.
- **Blend tail**: among others (`Lead`, `Among`) the samples are
  50 ms longer than the note or run, for its room.
- **Highest pitch**: F6 (MIDI 89), below 1 437.85 Hz, at any rate from
  8 kHz; the lowest, a man's C1 from 31.77 Hz, a woman's F2 from
  84.82 Hz (the compass is by the nearest key: a man's C1 from 31.7722 Hz,
  a woman's F2 from 84.8216 Hz, F6 up to, not including, 1 437.8456 Hz;
  at the edges the rounding decides).
- No consonants yet, no hum on a run's step, no casting of a choir.

## Unlike Tontreffer

From revision 2 on the voice differs from Tontreffer's in values, not in
code: F1 to F4 0.6 as wide, harmonics that waver more (9 % for a man, 12 % for a woman, was
4 %), more drift (11 cents, was 4), less shimmer (3.5 % and 1.2 %, was
6 %), a woman's jitter and shimmer no longer lower at high notes, a
vibrato that hardly brightens (n ^ 0.05, was 0.2) and is of another depth
in each take and starts elsewhere in its cycle. The tests sing Tontreffer's values too, sample for sample.

## Fitted to

The man's voice is fitted in Tontreffer to sung long tones, arpeggios and
scales of eleven men in VocalSet (C3–F4), the woman's to nine women
(C4–F5), both refitted over VocalSet, the Choral Singing Dataset and
Cantoría; their high notes and high band to the straight long tones of
seven of each; the bandwidths, how the voice wavers and how far personas differ to the
straight long tones, the vibrato to the scales and arpeggios, of the same
fourteen (the spread of personas also to three singers more); the voice
types' formants to the sections of the Choral Singing Dataset, checked
against Cantoría and the same fourteen; their
classical vowels to classically trained singers in VocalSet and KUG-VQS; the sung onset's approach to VocalSet; the glides
of a run to Annotated-VocalSet and vocadito. The hum's antiformant
follows Fujimura (1962). Every value is fitted to a group of singers,
none to one alone; the recordings are not part of chiff. See
[credits](../../CREDITS.md).
