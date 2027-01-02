# Voice

A singer, a man or a woman, on a vowel or humming.

```rust
let tenor = VoiceType::Tenor.singer().persona(7);
let voice = Instrument::Voice(Voice::new(tenor).phone(Vowel::O));
```

**Unstable**: its options and its sound may change in any release. Settled are who sings,
`Singer` and `VoiceType`, and [what a persona's seed promises](#what-a-seed-promises).

- **Plays**: notes and [melodies](#lines). No chords, harmonies or tonguing: a choir
  is a track for each singer.
- **Length**: a note is sung for its length, then fades out over 100 ms, a line over
  150 ms, less where the next one comes soon. A line begins to die away before its last
  note's end.

| Option | Values | Default |
|---|---|---|
| `singer` | who sings ([singer](#singer)) | needed |
| `phone` | a vowel or `Phone::Hum` ([phones](#phones)) | `Vowel::A` |
| `vowel_set` | `Contemporary`, or `Classical` for a trained singer's vowels | `Contemporary` |
| `vibrato` | a share of the singer's, 0 (straight) to 1 | 1 |
| `blend` | `Alone`, `Lead`, `Among` ([blend](#blend)) | `Alone` |
| `approach_for` | see [onset](#onset) | the note's own length |

## Singer

Start from a voice type, or from `Singer::male()` or `Singer::female()`, an average man
or woman. `persona(seed)` makes somebody else of the same kind, and the setters change
single traits.

### Voice types

| Type | Comfortable range (`VoiceType::range`) |
|---|---|
| `Bass` | C2 to E4 |
| `Baritone`, the same as `Singer::male()` | G2 to G4 |
| `Tenor` | C3 to C5 |
| `Alto` | F3 to F5 |
| `Mezzo` | A3 to A5 |
| `Soprano`, the same as `Singer::female()` | C4 to C6 |

The range is a guide, not a limit. `Singer::compass()` is what the singer is made for, C1
to F6 for a man and F2 to F6 for a woman. Very high notes come close to a plain tone.

### Personas

The same seed gives the same person. A man and a woman of one seed have nothing in
common, but voice types of one sex do: give singers who sing together seeds of their own.
Setters before `persona` move the middle it draws around, setters after it have the last
word:

```rust
let singer = Singer::female().persona(3).breath(1.2);
```

#### What a seed promises

- **Within a revision** of the voice (`revision(InstrumentKind::Voice)`), a seed gives
  the same persona.
- **In a later one** the persona keeps their character: to which side of the middle each
  trait lies, and about how far.
- **Not promised**: how much exactly, and how the voice sounds.
- **To keep a persona**, keep the voice type, the seed and what you set, not the fields:
  some traits cannot be read or set.

### Traits

| Field | What it sets | Default | From, to |
|---|---|---|---|
| `formant_scale` | below 1 a longer vocal tract, a darker voice | 1 | 0.8, 1.25 |
| `f2_scale` | the tongue further back (below 1) or front | 1 | 0.7, 1.2 |
| `tilt_db` | duller (above 0) or brighter, in dB per octave | 0 | −12, 12 |
| `breath` | how breathy | 1 | 0, 3 |
| `vibrato_rate` | in Hz | 5.5 | 3, 8 |
| `vibrato_depth` | how far it swings each way, in cents | 85 | 0, 140 |
| `attack` | how long a note takes to set in | 60 ms | 5, 300 ms |

A value outside is [`InvalidSinger`](../errors.md#errors-of-a-sound). A voice type sets
`formant_scale`.

## Phones

- `Vowel::A`, `E`, `I`, `O` and `U`, sung as the vowel set has them.
- `Vowel::Formants(VowelFormants::new(f1, f2))`: a vowel of your own, by its formants in
  Hz, with `.f3(hz)` if you know it. One the singer cannot sing is
  [`InvalidVowel`](../errors.md#invalidvowel).
- `Phone::Hum`: lips closed. Not within a melody sung on vowels, nor the other
  way round.

There are no consonants yet.

## Onset

A note slides onto its pitch from a little above or below, less on a short note and not
at all under 150 ms. `approach_for(length)` slides as a note of that length does, so that
a note starts the same however long it is held; `Micros(0)` starts on the pitch.

## Lines

A melody is sung in legato lines: each note glides to the next over 80 ms, whatever its
length. A note that repeats the pitch is sung on too, after a short dip in loudness. A new line
starts after a rest and with `Join::Onset(Onset::Natural)`. `TrackNote::phone` gives a note a vowel of
its own.

## Blend

For voices that sing together, each a sound or a track of its own:

- `VoiceBlend::Alone`: by itself.
- `VoiceBlend::Lead`: the voice the others are measured against, on its pitch.
- `VoiceBlend::Among`: up to 8 cents off its pitch, drawn from the seed.

`Lead` and `Among` have less vibrato and a little room around them, which rings 50 ms
longer. Give each singer a seed of its own, or their voices move in step.

## Seed

Seed 0 starts on time and keeps its vibrato's rate. Any other seed sings another take: it starts up
to 40 ms late, with a vibrato, a wavering and a breath of its own. Each line is
drawn from its first note's seed, by default the track's.

Fitted to groups of singers, never to one alone, from recordings named in the
[credits](../../CREDITS.md); [how it is built](../dev/instruments/voice.md).
