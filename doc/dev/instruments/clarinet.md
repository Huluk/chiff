# Clarinet: how it works

- **Use it:** [clarinet](../../instruments/clarinet.md)
- **Code:** `crates/chiff/src/instrument/clarinet/`, on the additive tone of `synth/`
- **Recipe:** [clarinet](../../../tuning/clarinet/README.md): the recordings, the fit and how close it comes

## Sound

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

## Kinds

- **Bass**: up to G♯2 as in the blend. Above, it is some 10 dB brighter
  from 2 kHz up than the B♭ clarinet at the same pitch, speaks sooner
  (10–90 % in about 80 ms at C♯3–A4, 25 ms from G5), and all its upper
  partials set in late, not the middle ones alone.
- **B♭**: the blend's from D3 up; below, its D3 held.

The bass clarinet's slurs are the B♭ clarinet's, changing at A3, where its
clarion register begins. Its breath is 7 dB louder than the B♭ clarinet's.

## Emphasis

[Emphasis](../../articulation.md#emphasis) changes the level of each partial against the
fundamental, by note and Hz (`emphasis.rs`), in dB in proportion to the emphasis. The note
is then brought to note loudness as any other. At 0.8 the partials are those of the
recorded ff, at −0.8 those of the pp; 1 and −1 go a quarter farther:

| Clarinet | Key | near | at 1 | at −1 |
|---|---|---|---|---|
| bass | G♯2 | 1 kHz | +1 dB | −23 dB |
| | | 4 kHz | +9 dB | −26 dB |
| B♭ | C4 | 1 kHz | +3 dB | −30 dB |
| | | 2.5 kHz | +6 dB | −40 dB |
| | D5 | 2.5 kHz | +5 dB | −23 dB |
| | | 4 kHz | +8 dB | −25 dB |

The reed closes for part of each cycle when blown hard and never when blown softly, so
the soft end lies much farther from the middle than the loud one.

The attack is the same at any emphasis, though the recorded pp notes rise about twice as
slowly: how a note starts is its onset's, and a tongued note goes on as one of the
clarinet's own attack 500 ms in, by when that has to be over. The breath keeps its
distance to the tone, as [recorded](../../../tuning/clarinet/README.md#emphasis) within a
few dB.

In a melody the notes of one pitch, seed and emphasis share a clip; in a run those of one
pitch and emphasis are rendered once.

## Length

A note is blown for the length, its tone and breath fading
out over 60 ms after it
([a note's length](../../concepts.md#a-notes-length)); so is a note of a
run before a rest, and the last. The others fade out over 50 ms up to
where the next begins. A note before a slurred one fades instead over the slur's crossfade,
20 ms below A4 and 50 ms from A4 (on the bass clarinet alone from A3),
which ends after the slurred note starts.

## Runs

Each note of a run speaks as the clarinet would at its place: a tongued
note quicker than its own attack, a slurred one crossfading from the
note before, the next setting in before the one before has gone. A
tongued note sounding longer than 550 ms goes on as a note of the
clarinet's own attack, so a long note sounds the same however it began.

## History

From revision 3 on the clarinet's breath differs from Tontreffer's in
values, not in code: 7 dB louder on the B♭ clarinet and 14 dB on the bass,
starting 3 dB stronger than it goes on (was 12), and on every note only
from below the note up (was above F6 alone). The kinds alone are chiff's own.
