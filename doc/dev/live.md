# Live playing, inside

How [live playing](../live.md) works. The code is in `crates/chiff/src/live/`.

A sound is rendered whole, and a live note's length is unknown. Yet the start of a note is
the same however long it is held, to the bit, on every instrument with `Capability::Live`. So
a voice plays from a short render and goes over to a longer one of the same note.

1. **Start** (`sounds.rs`): the first 0.4 s of each key, rendered ahead at an emphasis of 0,
   then at the other eight quarters. Rendered for at least `MIN_CLIP`, as the level needs it.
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
- The cello and the voice: their starts hang on the length.
- Slurs, for the flute, the clarinet and the guitar; a harp's or an organ's ornaments
  ([roadmap](roadmap.md)).
- A half pedal: a release would have to be asked for with the pedal's depth and end as
  that comes up.
- The pitch wheel, sostenuto and soft pedal.
- A seed for each stroke: every start would have to be rendered several times.
