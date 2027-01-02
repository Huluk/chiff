# Live playing, inside

How [live playing](../live.md) works. The code is in `crates/chiff/src/live/`.

A sound is rendered whole, and a live note's length is unknown. Yet the start of a note is
the same however long it is held, to the bit, on every instrument with `Capability::Live`. So
a voice plays from a short render and goes over to a longer one of the same note.

1. **Start** (`sounds.rs`): the first 0.4 s of each key, rendered ahead at an emphasis of 0,
   then at the other eight quarters. On the flute and the clarinet at least 0.3 s past where
   a slurred note is read from. Rendered for at least `MIN_CLIP`, as the level needs it.
   Until an emphasis is there a key takes the nearest that is, so that it never waits.
2. **Held on**: with 0.3 s or a quarter left, the voice asks for 4 s, then 16 s, then 60 s,
   each rendered from the note's start. It goes over in 20 ms: the flute below C2 and around
   F♯3 differs by up to 28 % between lengths, nothing else does (measured on every third key
   from 21 to 108, 0.6 and 4 s against 16 s).
3. **Let go**: strings have a release of their own (`Closing::Apart`), which depends on where
   it starts. The voice asks for one with a `lead`, 10 ms and a block. Whoever renders reads
   the player's clock and lets go `lead` later. The note's level is found once and shared
   (`Levels`), so the release follows without a step. If it comes too late, the player
   doubles the lead and asks again; when they come early the lead falls back. After 0.4 s it
   gives up and fades the note out. The other instruments fade out in the player.

## Slurs

On the flute and the clarinet, as `plan/melody.rs` has them in a track (`slurs.rs`): the voice
before fades out, and the next fades in, read from where its held level starts, at a rising
zero crossing. Live it differs in three things:

- **Later**: a track's slur starts 12 to 81 ms before its note, as the pitch changes on time.
  Live all of it moves to the key.
- **How long the next note lasts** is unknown, and a slur takes at most 0.4 of either note. It
  counts as long as the one before, so a trill's crossfades are short from its second slur on.
- **Cut short**: a voice that is struck or slurred from while it fades goes on from the level it
  has. A key whose voice still waits for its turn gives its place to the next.

A note that has sounded for less than 30 ms from its attack is not slurred from, by judgement:
the next would enter at its held level after hardly any sound, and two keys struck
nearly together would do so. `LivePlayer` keeps the keys held, in the order struck, for
slurring back. `a_slur_is_that_of_a_track_from_the_key_on` compares with tracks: within 0.2 %
of the peak.

### On the guitar

As `guitar/run.rs` has them in a track, on one string (`guitar/live.rs`), while
`LiveEvent::Slurs` is on. That is off at first, as keys held together are mostly chords.

- **From the string's state.** A track renders all slurs of a string from its pluck. Live
  that would cost more with each slur, 18 ms for a trill of 48 notes. `OnString` keeps how the
  string swings and what the body's resonators last put out, and renders on from there: 0.7
  to 0.8 ms a slur at any length (one core of a cloud server, 48 kHz). It is the track's
  sound within 2 × 10⁻⁷ of the peak, after 40 slurs too (`is_the_string_of_a_track`).
- **Who keeps it.** The renderers, one for each voice, from the first slur on
  (`Sounds::strings`), behind a lock the player never takes. Each slur is a `step`. A voice
  asks for one at a time and waits for it, so steps are taken in order on any number of
  threads; what was asked for before a slur and comes after it is left out.
- **When.** Asked for with the `lead` of a release, so some 10 ms and a block after the key.
  Until then the note before sounds on. A slur that comes a little late is joined where it
  would be by then, over 20 ms. 50 ms after the key the player gives up and plucks it, from
  its start rendered ahead; 50 is by judgement.
- **Half the rate.** At 48 kHz the string is rendered at 24 kHz. Changes wait 16 samples of
  that, and for the slur before to have settled (3 ms, a pluck some 13 ms), so that the way
  back to the full rate does not reach behind them.
- **Level**: the first note's, as in a track; the keys' gains go over in the 3 ms the string
  takes.
- **Held on**: 0.5 s with the slur, then 4, 16 and 60 s from it. **Let go**: the string damped
  from its state, as a track does; the lone note's hand on the string is left out.

Which string, by judgement (`Neck` in `slurs.rs`, `LivePlayer::string_for`):

- From the key held nearest in pitch, up to 4 semitones, what a hand reaches without moving.
  A track slurs any interval.
- On the string that key was plucked on. A track knows the lowest note to come and takes the
  string for that; live, a note below the open string is plucked on another.
- Keys within 30 ms are a chord, plucked.
- A key let go waits 15 ms for the next before its string is damped, while slurs are on.

Rejected: hammer-ons for any two keys held, without a pedal, as no chord could be played then.

Rejected for all three: a flag on each note, as every caller would have to write the rules of
the keys.

## Threads

The player shares no lock with the renderers. Requests, answers and spent samples go
through three bounded `sync_channel`s, of which it only uses `try_send` and `try_recv`: those
neither allocate nor take a lock while nobody blocks on the other end, and nobody does. That is why
`render_next` gives false instead of waiting. Samples go back to be freed where rendering is
done. `tests/live_allocates_nothing.rs` counts allocations.

Rejected: a renderer that waits for work, as waking it takes a system call on the audio
thread; models that render block by block, as each would have to be written anew.

## The peak limit

`limiter.rs` works in cells of 1 ms and looks one ahead. The timeline's limiter mixes 23 ms
ahead, too long for a key.

## Measured

On four cores of a cloud server at 48 kHz, two threads rendering and blocks of 256 samples in
real time, a tune over three-note chords: all keys ready after 0.12 to 0.26 s, the slowest
block 0.3 ms of the 5.3 there are.

## Left out for now

- C, Dart and JavaScript.
- The bowed cello and the voice: their starts hang on the length.
- A harp's or an organ's ornaments ([roadmap](roadmap.md)).
- A half pedal: a release would have to be asked for with the pedal's depth and end as
  that comes up.
- The pitch wheel, sostenuto and soft pedal.
- A seed for each stroke: every start would have to be rendered several times.
