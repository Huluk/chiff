// What player.test.js calls in the page.
import { ChiffPlayer, Session, Timeline, init } from "../src/index.js";

const RATE = 48000;

const note = (key, at) => ({
  note: { pitch: { key }, start: at * 400000, length: 400000 },
});
globalThis.piece = {
  tracks: [
    {
      instrument: { harp: {} },
      style: "melody",
      events: [72, 76, 79, 84, 79, 76].map(note),
    },
    {
      instrument: { flute: {} },
      style: "melody",
      gain_db: -6,
      events: [60, 64, 67, 64].map(note),
    },
  ],
};

globalThis.sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
globalThis.once = (target, type) =>
  new Promise((resolve) =>
    target.addEventListener(type, resolve, { once: true }),
  );

/** The piece as a timeline on this page has it. */
globalThis.mixed = ({ tracks }) => {
  const session = new Session({ sample_rate: RATE });
  const timeline = new Timeline(RATE);
  for (const track of tracks) timeline.addTrack(session, track);
  while (timeline.renderNext(0));
  const samples = new Float32Array(timeline.samples);
  timeline.mixer().fill(samples);
  return samples;
};

const recorder = `registerProcessor("recorder", class extends AudioWorkletProcessor {
  process([[input]]) {
    if (input) this.port.postMessage(input.slice());
    return true;
  }
});`;

/** A player, and what it has played so far. */
globalThis.setUp = async (options) => {
  const context = new AudioContext({ sampleRate: RATE });
  await context.audioWorklet.addModule(
    URL.createObjectURL(new Blob([recorder], { type: "text/javascript" })),
  );
  await context.resume();
  const player = await ChiffPlayer.create(context, options);
  const recording = new AudioWorkletNode(context, "recorder");
  const blocks = [];
  recording.port.onmessage = ({ data }) => blocks.push(data);
  player.node.connect(recording).connect(context.destination);
  const heard = async () => {
    await sleep(100);
    return blocks.flatMap((block) => [...block]);
  };
  return { player, heard };
};

await init();
globalThis.ready = true;
