import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { before, test } from "node:test";

import {
  Audio,
  Rubato,
  Session,
  Timeline,
  arrangeFingerstyle,
  arrangeLeftHand,
  findOrnaments,
  arrangeRightHand,
  arrangeStrums,
  findChords,
  findDownbeat,
  findGrip,
  findKey,
  findVoicings,
  hasOrgan,
  initSync,
  readMidi,
  render,
} from "../wasm/chiff.js";

const file = (path) => readFileSync(new URL(path, import.meta.url));
const RATE = 24000;
const note = (key, start, length = 500000) => ({
  note: { pitch: { key }, start, length },
});
const melody = {
  instrument: { harp: {} },
  style: "melody",
  events: [note(72, 0), note(76, 500000), note(79, 1000000, 1000000)],
};

before(() => initSync({ module: file("../wasm/chiff_bg.wasm") }));

const rendered = (timeline) => {
  while (timeline.renderNext(0));
  const samples = new Float32Array(timeline.samples);
  assert.equal(timeline.mixer().fill(samples), samples.length);
  return samples;
};

test("renders a sound given as an object or as text", () => {
  const request = {
    note: { instrument: { piano: {} }, hz: 440, length: 250000 },
  };
  const { samples, held, leadIn } = render(request, 48000);
  assert.equal(held, 12000);
  assert.equal(leadIn, 0);
  assert.ok(samples.length > held);
  assert.ok(samples.some((sample) => Math.abs(sample) > 0.05));
  assert.deepEqual(render(JSON.stringify(request), 48000).samples, samples);
});

test("says what it refuses, and where", () => {
  const refuses = (call, expected) =>
    assert.throws(call, (error) => {
      assert.ok(error instanceof Error);
      const { name, code, track, event } = error;
      assert.deepEqual({ name, code, track, event }, {
        name: "ChiffError",
        track: undefined,
        event: undefined,
        ...expected,
      });
      return true;
    });
  const flute = { instrument: { flute: {} }, hz: -1, length: 1000 };
  refuses(() => render({ note: flute }, 48000), { code: "invalid_pitch" });
  refuses(() => render({ note: flute }, 1), { code: "invalid_sample_rate" });
  refuses(() => render({}, 48000), { code: "bad_json" });
  refuses(() => render(undefined, 48000), { code: "bad_json" });
  const session = new Session({ sample_rate: RATE });
  const wrong = { ...melody, events: [note(72, 0), note(300, 500000)] };
  const timeline = new Timeline(RATE);
  refuses(() => timeline.addTrack(session, wrong), {
    code: "invalid_key",
    track: 0,
    event: 1,
  });
  const late = { ...melody, events: [note(72, -5)] };
  refuses(() => timeline.addTrack(session, late), {
    code: "invalid_start",
    track: 0,
    event: 0,
  });
  refuses(() => timeline.addTrack(session, melody, NaN), {
    code: "invalid_start",
  });
});

test("plays the piece of the C interface's tests", () => {
  const piece = JSON.parse(file("../../crates/chiff-c/fixtures/piece.json"));
  const session = new Session(piece.session);
  const timeline = new Timeline(piece.session.sample_rate);
  for (const track of piece.tracks) timeline.addTrack(session, track);
  assert.ok(Number.isFinite(timeline.estimate()));
  assert.ok(timeline.held > 0 && timeline.held < timeline.samples);
  assert.ok(rendered(timeline).some((sample) => Math.abs(sample) > 0.05));
});

test("renders a track as a timeline of it does", () => {
  const session = new Session({ sample_rate: RATE });
  const timeline = new Timeline(RATE);
  timeline.addTrack(session, melody);
  const { samples, held, leadIn } = session.render(melody);
  assert.deepEqual(samples, rendered(timeline));
  assert.deepEqual([held, leadIn], [timeline.held, timeline.leadIn]);
  assert.throws(() => session.render({ ...melody, style: "hits" }), {
    code: "unsupported",
    track: 0,
  });
});

test("mixes a timeline the same from any start", () => {
  const session = new Session({ sample_rate: RATE });
  const timeline = new Timeline(RATE);
  timeline.addTrack(session, melody);
  const click = new Audio(new Float32Array(100).fill(0.25), RATE);
  timeline.addAudio(click, 500000, -6);
  timeline.addAudio(click, 1500000);
  assert.equal(timeline.ready(0), 0);
  assert.equal(timeline.measure(), undefined);
  const whole = rendered(timeline);
  assert.equal(timeline.ready(0), timeline.samples);
  const { loudest, peak } = timeline.measure();
  assert.ok(Math.abs(loudest - timeline.estimate()) < 3);
  assert.ok(peak <= -1 + 1e-6);
  const mixer = timeline.mixer();
  const start = timeline.sampleAt(700000);
  assert.equal(start, timeline.leadIn + 0.7 * RATE);
  assert.ok(timeline.leadIn > 0 && timeline.leadIn < 0.1 * RATE);
  mixer.seek(start);
  const block = new Float32Array(1000);
  assert.equal(mixer.fill(block), 1000);
  assert.equal(mixer.position, start + 1000);
  assert.deepEqual(block, whole.slice(start, start + 1000));

  const again = Timeline.sharing(timeline);
  again.addTrack(session, melody);
  assert.equal(again.renderNext(0), false);
});

test("mixes in stereo where asked to", () => {
  const timeline = new Timeline(48000, true);
  assert.equal(timeline.mixer().channels, 1);
  timeline.stereo(6);
  timeline.addAudio(new Audio(new Float32Array([1, 1]), 48000), 0, 0, 1);
  const mixer = timeline.mixer();
  assert.deepEqual([mixer.channels, mixer.samples], [2, 21]);
  const block = new Float32Array(42);
  assert.equal(mixer.fill(block), 42);
  assert.deepEqual([block[0], block[37]], [0, 0]);
  assert.ok(Math.abs(block[1] / block[38] - 1.9953) < 1e-3);
  assert.throws(() => timeline.stereo(8, -1), { code: "invalid_stereo" });
  const click = new Audio(new Float32Array(1), 48000);
  assert.throws(() => timeline.addAudio(click, 0, 0, 2), {
    code: "invalid_pan",
  });
});

test("rings on in a room where asked to", () => {
  const timeline = new Timeline(48000, true);
  timeline.addAudio(new Audio(new Float32Array([1]), 48000));
  timeline.room("church", 0.5);
  assert.equal(timeline.held, 1);
  assert.ok(timeline.samples > 2 * 48000);
  const block = new Float32Array(48000);
  assert.equal(timeline.mixer().fill(block), 48000);
  assert.ok(block[0] > 0.5 && block[0] < 1);
  assert.ok(block.subarray(24000).some((s) => Math.abs(s) > 1e-4));
  for (const kind of ["small", "hall"]) timeline.room(kind);
  timeline.room();
  assert.equal(timeline.samples, 1);
  assert.throws(() => timeline.room("cave"), { code: "invalid_room" });
  assert.throws(() => timeline.room("hall", 1.1), { code: "invalid_room" });
});

test("plays tracks in a rubato", () => {
  const session = new Session({ sample_rate: RATE });
  const rubato = new Rubato(melody, { strength: 1 });
  const timeline = new Timeline(RATE);
  timeline.addTrackInRubato(session, melody, rubato);
  timeline.addTrackInRubato(session, melody, rubato);
  const straight = new Timeline(RATE);
  straight.addTrack(session, melody);
  assert.notEqual(timeline.samples, straight.samples);
  assert.equal(rubato.at(0), 0);
});

test("writes a left hand that can be added to the track", () => {
  const key = { tonic: 0, mode: "major" };
  const hand = arrangeLeftHand(melody, { bars: [0, 2000000], beats: 4, key });
  assert.ok(hand.length > 0);
  const both = {
    ...melody,
    style: { harmony: { lead: "highest" } },
    events: [...melody.events, ...hand],
  };
  new Timeline(RATE).addTrack(new Session({ sample_rate: RATE }), both);
});

test("writes notes for the right hand", () => {
  const piano = { ...melody, instrument: { piano: {} } };
  const key = { tonic: 0, mode: "major" };
  const hand = { bars: [0, 2000000], beats: 4, key, amount: 1 };
  assert.ok(arrangeRightHand(piano, hand).length > 0);
  const organ = { ...melody, instrument: { organ: {} } };
  const usual = arrangeRightHand(organ, hand);
  assert.ok(usual.length > 0);
  const voice = (figure) => arrangeRightHand(organ, { ...hand, figure });
  assert.deepEqual(voice("second_voice"), usual);
  assert.notDeepEqual(voice("moving_voice"), usual);
  const flute = { ...melody, instrument: { flute: {} } };
  assert.throws(() => arrangeRightHand(flute, hand), /right_hand: /);
});

test("has a guitar accompany its tune", () => {
  const guitar = { ...melody, instrument: { guitar: {} } };
  const key = { tonic: 0, mode: "major" };
  const request = { bars: [0, 2000000], beats: 4, key };
  const added = arrangeFingerstyle(guitar, request);
  assert.ok(added.length > 0);
  assert.throws(() => arrangeFingerstyle(melody, request), /fingerstyle: /);
  assert.throws(() => arrangeLeftHand(guitar, request), /left_hand: /);
});

test("returns the ornaments of a track, to give them back", () => {
  const harp = { ...melody, instrument: { harp: {} } };
  const improvised = { bars: [0, 2000000], beats: 4, amount: 1 };
  const chosen = findOrnaments({ ...harp, ornaments: { improvised } });
  assert.ok(chosen.length > 0);
  const given = { ...harp, ornaments: { given: chosen } };
  assert.deepEqual(findOrnaments(given), chosen);
  assert.deepEqual(findOrnaments(harp), []);
});

test("reads a MIDI file into tracks", () => {
  // A quarter of C4 on a violin.
  const text = (chars) => [...chars].map((c) => c.charCodeAt(0));
  const bytes = Uint8Array.from([
    ...[...text("MThd"), 0, 0, 0, 6, 0, 0, 0, 1, 0, 96],
    ...[...text("MTrk"), 0, 0, 0, 15, 0, 0xc0, 40],
    ...[0, 0x90, 60, 80, 96, 0x80, 60, 0, 0, 0xff, 0x2f, 0],
  ]);
  const [violin] = readMidi(bytes).parts;
  assert.deepEqual([violin.program, violin.track], [40, null]);
  const { bars, parts } = readMidi(bytes, { instruments: [{ flute: {} }] });
  assert.deepEqual(bars, [0, 2000000]);
  const timeline = new Timeline(RATE);
  timeline.addTrack(new Session({ sample_rate: RATE }), parts[0].track);
  assert.equal(timeline.held, timeline.leadIn + RATE / 2);
  assert.throws(() => readMidi(bytes.slice(4)), { code: "invalid_midi" });
});

test("finds chords for a tune", () => {
  const keys = [60, 64, 67, 64, 67, 71, 74, 71, 60];
  const notes = keys.map((key, i) => ({ key, start: i * 480, length: 480 }));
  const key = { tonic: 0, mode: "major" };
  const chords = findChords({ key, quarter: 480, notes });
  assert.deepEqual(chords, [
    [0, { root: 0, kind: "major" }],
    [1920, { root: 7, kind: "major" }],
    [3840, { root: 0, kind: "major" }],
  ]);
});

test("finds the keys to play chords on", () => {
  const chords = [
    { root: 0, kind: "major" },
    { root: 9, kind: "minor" },
  ];
  assert.deepEqual(findVoicings(chords), [
    [48, 52, 55, 60],
    [45, 52, 57, 60],
  ]);
  assert.deepEqual(findVoicings([]), []);
  assert.throws(() => findVoicings([{ root: 0, kind: "sus" }]), {
    code: "bad_json",
  });
});

test("finds the key of a tune", () => {
  const keys = [62, 65, 69, 71, 69, 72, 69, 67, 65, 64, 62];
  const notes = keys.map((key, i) => ({ key, start: i * 480, length: 480 }));
  const tune = { quarter: 480, notes };
  assert.deepEqual(findKey(tune), { tonic: 2, mode: "dorian" });
  const flat = { ...tune, signature: -1 };
  assert.deepEqual(findKey(flat), { tonic: 2, mode: "minor" });
  assert.equal(findKey({ quarter: 480, notes: [] }), null);
  assert.throws(() => findKey({ ...tune, signature: 8 }), {
    code: "invalid_tune",
  });
});

test("strums a tune by its chords", () => {
  const notes = [0, 1, 2].map((i) => ({
    key: 60,
    start: i * 480,
    length: 480,
  }));
  const tune = { quarter: 480, metre: { beats: 3, unit: 4 }, notes };
  const chord = { root: 0, kind: "major" };
  const strums = arrangeStrums(tune, { chords: [[0, chord]] });
  assert.deepEqual(strums.map((s) => s.start), [0, 480, 960]);
  assert.deepEqual(strums[0], {
    keys: findGrip({ chord }),
    start: 0,
    length: 1440,
    direction: "rising",
    gain_db: 0,
    emphasis: 0,
  });
  const bossa = { chords: [[0, chord]], style: "bossa_nova" };
  assert.deepEqual(arrangeStrums(tune, bossa)[1].spread, { offsets: [0, 0, 0] });
  assert.throws(() => arrangeStrums(tune, {}), { code: "bad_json" });
});

test("finds the downbeat of a tune", () => {
  let start = 0;
  const notes = [[55, 1], [60, 2], [64, 1], [67, 1], [60, 4]].map(
    ([key, quarters]) => {
      const note = { key, start, length: quarters * 480 };
      start += note.length;
      return note;
    },
  );
  assert.equal(findDownbeat({ quarter: 480, notes }), 480);
});

test("tells the peak of what is rendered", () => {
  const timeline = new Timeline(RATE, true);
  assert.equal(timeline.peak(), 0);
  timeline.addAudio(new Audio(new Float32Array([0.5, -2]), RATE));
  assert.equal(timeline.peak(), 2);
  assert.equal(timeline.mixer().sampleRate, RATE);
});

test("plays the organ only where it is built in", () => {
  const organ = {
    note: { instrument: { organ: {} }, hz: 440, length: 100000 },
  };
  if (hasOrgan()) assert.ok(render(organ, RATE).samples.length > 0);
  else assert.throws(() => render(organ, RATE), { code: "missing_data" });
  assert.throws(() => render(organ, RATE, false), { code: "missing_data" });
  const track = { ...melody, instrument: { organ: {} } };
  const without = new Session({ sample_rate: RATE }, false);
  assert.throws(() => new Timeline(RATE).addTrack(without, track), {
    code: "missing_data",
  });
});
