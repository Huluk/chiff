# Tried and set aside

What was tried on the way to today's sounds and not kept, or kept only by
ear, so that nobody has to find it out again. Most of it was done on the
models' first versions, in Dart in Tontreffer, before chiff fitted some of
them anew: the verdicts are worth knowing, the exact numbers belong to the
models of then. The recordings named here are in the
[credits](../../CREDITS.md).

- [Voice: the high band](#voice-the-high-band)
- [Voice: the fit to singers](#voice-the-fit-to-singers)
- [Voices together](#voices-together)
- [Harp](#harp)
- [Flute](#flute)
- [Clarinet: slurs](#clarinet-slurs)
- [Organ](#organ)

## Voice: the high band

December 2026, on men's E and I, which sounded covered, as through a bad
microphone; women's were fine. The [roadmap](roadmap.md#later-versions)
says what is still to try.

### How it was measured

Straight long tones at C4 of VocalSet's (CC BY 4.0) seven men of the train
split, as medians, and two of the validation split, against renders of the
same length and window.

- **Bark RMS**: RMS difference in dB between a file's Bark band profile
  and the train median.
- **HGR**, harmonics-to-gap ratio: the level of the harmonics' peaks over
  the level between them, in dB. Higher is cleaner. Train medians, E / I:
  31.7 / 35.3 at 1–2 kHz, 32.3 / 32.3 at 2–4 kHz, 18.3 / 19.2 at 4–8 kHz.
- **Bursts above 4 kHz**, of the high-passed signal's envelope in each
  period of the folds: the ratio of peak to mean, the sync share (how much
  of the envelope's variance repeats from period to period) and the burst's
  width as a share of the period.

### The band as built

A floor under the harmonics above 4 kHz, in place of the poles the formant
cascade lacks there: each at least at the cascade's level at 4 kHz, moved
by an offset for the vowel, voice and vowel set, and 3 dB louder per
octave. Harmonics up to 10 kHz. An offset above 0 fades in from 3.36 to
4.76 kHz, as in full from 4 kHz it made a step of up to 13 dB.

It closed the gap by the numbers: at 6–8 kHz the voice lay at −103 dB
against the total, the recordings at −37 to −42; the Bark RMS above
4.4 kHz fell from 64–68 dB to 1–5 dB. On a phone's speaker it buzzed.

### Variants

"No gain" is by ear, 2026-12-19: none of the variants tried after the floor
sounded clearer than the floor alone.

| Tried | Result | Verdict |
|---|---|---|
| the floor, breath above 4 kHz 10 dB quieter | HGR 29.9 / 28.7 at 2–4 kHz, 23.5 / 23.5 at 4–8 kHz | built, later without the cut in breath, which moved HGR by 1.1 dB at most |
| four fixed peaks on the floor (4.8, 6.3, 7.3, 8.4 kHz) | levels within 1–2 dB of the flat floor, HGR unchanged | not kept: such peaks belong to each singer |
| E at the singers' F1 and F2, I with narrower formants | Bark profile below 4.4 kHz moves by under 1.2 dB | heard as another shade of vowel, not as clarity |
| sharper pulse: folds closing in 0.06 or 0.03 of a period (then 0.13), or an LF pulse, Rd 0.3 to 1 | 4–10 kHz moves by at most 1.5 dB | not the cause |
| a tail of poles, every 1 kHz from 7.2 kHz, 500 Hz wide | E at 6–8 kHz from −103 to −49 dB; Bark RMS 9.2 (E), 17.9 (I) | works, never fitted: the physical alternative to the floor |
| no flutter of harmonics, no wandering formants | sync share 0.96 to 0.99, levels within 0.7 dB | not the cause |
| breath above 3 kHz gated to the bursts | HGR within 0.8 dB | not the cause: breath lies 23 dB under the harmonics there |
| noise shaped as the harmonics above 4 kHz, gated to one burst a period | HGR within 1.2 dB of the singers', bursts as before | not the cause |
| harmonics above 4 kHz delayed anew each period, SD 5 µs | HGR at 4–8 kHz from 23.5 to 19.8, the singers' level | no gain; at 100 µs no harmonics are left |
| the same with half the jitter (6 cents) and noise | HGR 17.5 / 18.0 at 4–8 kHz, as the singers | no gain |
| phases above 4 kHz as of ringing poles | levels within 0.3 dB, bursts narrower and sharper | the wrong way |
| a fixed random phase for each harmonic above 4 kHz | I: sync share 0.58, width 0.52 (singers 0.40, 0.40); E stays locked, 0.86 | no gain |

### What the recordings say

- The missing band was the main difference. Rough noise at 1–4 kHz, heard
  as sandpaper, came from too much breath in the renders first compared.
- With the floor, the renders were 4–9 dB cleaner than the singers at
  4–8 kHz. The noise between harmonics there comes from pitch jitter, which
  grows with the harmonic's number, not from breath: 6 cents of jitter for
  12 raises HGR from 23.5 to 29.7.
- The singers' bursts above 4 kHz are broad (0.33–0.40 of the period),
  loosely locked (sync share 0.40–0.54) and flat (peak to mean 1.6–1.7);
  the renders' tightly locked (0.96–0.98) and peaked (2.2–3.0). Only
  scattered phases break the lock, and only on I. So looser phases, tried
  twice, gave no gain by themselves; whether they cure the buzz of a
  phone's speaker was not tested.
- Singers have 2 to 6 peaks between 4.5 and 10.3 kHz, the same on every
  vowel (SD 20–155 Hz) and different from singer to singer. Poles at those
  frequencies cannot carry the level with a Rosenberg pulse.
- Below 4.4 kHz the voice lay 4.0 (E) and 7.2 dB RMS (I) from the train
  median; each validation singer lay 7.9–12.9 dB from it.

Open: a tail of poles fitted to the train men in place of the floor, and
why E stays locked even with scattered phases (perhaps its strong F5 near
3.9 kHz).

## Voice: the fit to singers

The second fit, over 40 singers of VocalSet, the Choral Singing Dataset and
Cantoría (all CC BY 4.0), whose choices by ear are in
[`tuning/voice/inputs.toml`](../../tuning/voice/inputs.toml). For whoever
builds the [voice's recipe](../../tuning/voice/README.md) further.

**The limit is the kind of model.** 6–11 dB of error for each harmonic
remained. With every formant free for each person and vowel 7.7 dB still
did, where two like notes of one person differ by 3.9 dB. More features of
formants or pulse do not pay. If it is ever needed: a learned correction of
the harmonics' levels on top of the model, not a network for the waveform,
which would not promise the pitch and has no data outside F2–F♯5.

**Tested and rejected**

- An LF pulse: a Rosenberg pulse with a tilt fits better.
- The voice as a waveform, period by period, through formant filters: no
  difference to be heard.
- F1 kept above 1.3 × the pitch (1.1 × it was).
- Pulse and tilt as a line over pitch.
- A boost of the singer's formant: the excess at 4–6.5 kHz is breath.
- F1 rising with pitch, for a vowel or for a singer: no evidence, and it
  overlaps with F1 following a high note.
- F1 wider only while it is raised: mends I and U at the top, costs
  elsewhere.
- How long the folds open, as a trait of a singer: adds nothing beside
  their closing and the tilt.
- A vibrato delay for each singer: nearly all set in at once, sooner than
  can be measured.

**What a singer's traits are worth**, by how they agree between halves of
one person's recordings

- Reliable: the vibrato's rate and depth, the formant scale, the F2 scale
  (the strongest: 15 of 20 singers fit worse without it, none better), and
  breath from straight tones in the middle half of the range.
- Only as a range, set by ear: tilt and closing. They hold the distance to
  the microphone and habitual loudness too, and trade off in a fit, so move
  one of them for a singer, not both, except in falsetto.
- Rough: the attack, from VocalSet only.
- Not to be used: tilt, closing and breath from choirs; anything outside
  F2–F♯5.

**How to fit**

- Formants from VocalSet alone, where the vowels are known and the room is
  one; in the choirs the best of the five vowels counts for a note.
- One correction of colour for each collection, without its mean and slope.
- Hold back whole recordings, not notes.
- Breath from straight tones only: vibrato smears harmonics into the gaps,
  10 dB too much.
- Start each fit from several points: from one, results varied by ±1 dB.
- Weight every third-octave band alike, and do not judge by the overall
  error alone: it hid a fault of 6 dB in women's F1. Check the notes where
  a harmonic meets a formant.
- Look at which notes are missing: strong vibrato fell below the voicing
  threshold, 36 % of the notes were lost, and the results leaned towards
  straight singing.
- The ear decides what is kept, not the error.

**High notes.** What made women's top notes noisy, one source at a time at
F5 against the harmonics (recordings −44 dB): breath −16 dB, shimmer −21,
jitter −32, flutter and drift below −76. The difference between the first
two harmonics hardly trades with the overall error.

**Known remainder.** At the top of the range E, O and U were too loud below
500 Hz. A countertenor fits a man's voice worse: falsetto needs a pulse of
its own.

## Voices together

Summed to mono, harmonics that two voices share swing by about 20 dB and
lie 10 dB under their median for 7–10 % of the time. A
[blend](../instruments/voice.md#blend) counters that with a shallower vibrato,
voices up to 8 cents off their pitch and a room for each. Together they
sound far better than without, and are kept for that; but measured over 32
chords none of them moves the swing or the time in a hole by more than about
3 dB or 3 points. Two equal partials at random phases cancel that often by
themselves. Stereo should help, now that it is there: each voice at a pan of
its own. Not measured yet.

## Harp

Both harps, against VCSL's (CC0). Since December 2026 each string is taken from
its recordings, the folk harp's from Etherealwinds Harp II (CC BY 4.0), see the [recipe](../../tuning/harp/README.md):

- **One smooth harp** sounded like a video game: decays, brightness and body
  fitted as curves over all strings gave every note the same pattern of
  partials, 9–11 dB too strong from 900 to 2500 Hz. Adding beats and a noise at
  the pluck to it was barely heard. The distance from the recorded notes in a
  melody (RMS over bands and time) fell from 8.8 to 4.2 dB on the folk harp and
  from 6.8 to 3.3 on the concert harp with strings taken one by one.
- **Noise of finger and wood** as a layer of its own sounded flat and unrelated
  to the tone. What stays is a board of the piano's resonances that the string
  itself sets ringing, without its burst of noise and its thump: 3 dB was
  preferred by ear to none and to 10 dB.
- **A quick slip off the finger**, 3 ms on every string, made low strings
  thump, 20 dB too loud below 200 Hz.
- **The seed picking one of the neighbouring strings** for each note, to vary them:
  a scale lost the strings of its own, and a change of string is not what a real
  harp does. Now the string is fixed by pitch and the pluck varies.
- **Plucks between two recorded ones** differed by 2 dB, where real ones do by 4.5
  to 5: each partial drawn by itself gives 4.
- **Strings evened out fully** differed by less (2.7 dB) than two plucks of one
  string; half way was chosen. By ear these were hardly told apart.
- **Still missing**: the low thump at the start of notes from about C5 up.

Of the harp before, whose strings were smooth curves:

- **The pluck is not a burst of noise.** It was read as one from windows
  too short to part the partials of low notes (23 ms at D2, whose partials
  lie 73 Hz apart). Made so, it sat on the tone as a sound of its own. It
  is the string's own treble, bright and gone within 0.1–0.2 s.
- **The echo in the bass** was partials from 1 to 4 kHz ringing as long as
  the low ones, as losses went by the partial's number alone. So partials
  above 800 Hz lose more. Losses growing from 0 Hz, by the frequency or its
  square, damped 2–4 kHz or the middle below 1 kHz too hard.
- **A buzz in the bass** came from partials that start in phase and so
  arrive as one short burst a period. All-passes that spread the partials
  above 250 Hz over about a period bring the deepest dip within a period to
  within 4 dB of the recordings (D2 8 dB). Set aside: signs flipped at
  random (some notes nearly as peaked), the Rudin–Shapiro sequence (no
  better, as the partials differ much in strength), the best of 32 random
  patterns of signs (about as good, but arbitrary from note to note), and
  spreading over half a period (dips deeper again).
- **Decays** of high notes are fitted over the first 0.8 s. Over 1.5 s the
  upper partials had sunk into the noise, and the top rang shrill.

## Flute

- **Breath** as broadband noise sounded like a layer of its own; as tonal
  breath in narrow bands around the overtones it was set aside too.
- **Overtones that set in late** come sooner below C3, where no flute
  plays: a fundamental alone for 45 ms misled a pitch detector at C2.

## Clarinet: slurs

The crossfades of slurs (out / in / shared, in ms) are fitted to slurred
pairs of the ChoraleBricks chorales (CC BY 4.0) and the URMP pieces (CC0).
The error sums the squared distances of four measures from the recorded
medians, each in half its interquartile range; the medians of the train
recordings in brackets.

| Register | Fades | Both above −20 dB (ms) | Cross (dB) | Dip (dB) | Error, train | Error, validation |
|---|---|---|---|---|---|---|
| **below A4** | **20/30/20** | 32 (33) | −7.4 (−8.8) | −4.4 (−3.4) | 0.62 | 3.04 |
| below A4 | 40/40/40 | 36 (33) | −6.5 (−8.8) | −3.6 (−3.4) | 2.06 | 9.28 |
| **A4–A♯5** | **50/40/40** | 24 (27.5) | −10.4 (−10.1) | −6.9 (−6.0) | 1.62 | 1.88 |
| A4–A♯5 | 70/50/50 | 28 (27.5) | −9.3 (−10.1) | −7.8 (−6.0) | 0.77 | 3.83 |
| A4–A♯5 | 90/110/80 | 40 (27.5) | −10.1 (−10.1) | −9.3 (−6.0) | 3.72 | 3.50 |

In bold what is played. How far to trust it:

- **Circular**: the recordings mark no slurs, so a pair counts as slurred
  where its notes meet within 10 ms and dip by less than 12 dB, the dip
  that is then fitted. A cut at 9 or 15 dB changes no choice.
- **Thin**: 78 train and 18 validation pairs below A4, 54 and 18 from A4;
  one URMP piece holds 102 of them, one chorale 20. No pair lies above
  A♯5, where the row from A4 is reused.
- 50/40/40 was first fitted on all the chorales, so its validation error is
  not held out. 70/50/50 fits one URMP piece and carries over worse.

Not adopted either: the slow wandering of the overtones by 3–10 dB within a
note.

## Organ

- Not taken as models: a full organ, whose weak fundamental in the bass,
  under a rank an octave lower, invites hearing the wrong octave; and
  stopped flutes for the whole organ, too close to the flute.
- A lasting wind noise was hard to set beside a flute's breath, and left
  out.
- What is known of the reeds is with their data, in
  [`chiff-organ`](../../crates/chiff-organ/README.md#the-reeds-as-modelled).
