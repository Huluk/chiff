// Renders a piece ahead of what the worklet plays (player.js).

import init, {
  Audio,
  Rubato,
  Session,
  Timeline,
} from "../wasm/chiff.js";

/** Samples in a message to the worklet. */
const CHUNK = 4096;
/** Seconds sent ahead of what is played. */
const AHEAD = 0.5;

let rate;
let ready;
let worklet;
let timeline = null;
let mixer = null;
let epoch = 0;
/** Chunks of this epoch sent and not yet played. */
let waiting = 0;
let atEnd = true;
let allRendered = true;
let running = false;

// Wakes the loop after the messages that wait, without a timer's delay.
const turn = new MessageChannel();
turn.port1.onmessage = step;

onmessage = async ({ data }) => {
  if (data.start) {
    rate = data.start.rate;
    ready = init(
      data.start.wasm && { module_or_path: data.start.wasm },
    );
    // Told by the load that waits for it.
    ready.catch(() => {});
    worklet = data.samples;
    worklet.onmessage = ({ data }) => {
      if (data.epoch !== epoch) return;
      waiting -= 1;
      run();
    };
    return;
  }
  epoch = data.epoch;
  if (data.load) {
    drop();
    try {
      await ready;
    } catch (error) {
      fail({ message: error.message, code: "not_loaded" }, data.epoch);
      return;
    }
    // Overtaken while the module loaded.
    if (data.epoch !== epoch) return;
    try {
      timeline = planned(data.load);
      mixer = timeline.mixer();
    } catch (error) {
      fail(error, data.epoch);
      return;
    }
    postMessage({ loaded: timeline.samples, leadIn: timeline.leadIn, epoch });
    from(0);
  } else if (mixer) {
    from(data.seek);
  }
};

function drop() {
  mixer?.free();
  timeline?.free();
  mixer = null;
  timeline = null;
}

function planned({ tracks, session, rubato, audio = [] }) {
  const under = new Session({ ...session, sample_rate: rate });
  const timeline = new Timeline(rate);
  let shared = null;
  try {
    if (rubato) {
      const { from, ...style } = rubato;
      shared = new Rubato(tracks[from], style);
    }
    tracks.forEach((track, index) => {
      try {
        if (shared) timeline.addTrackInRubato(under, track, shared);
        else timeline.addTrack(under, track);
      } catch (error) {
        // Each was planned alone, as track 0.
        if (error.track !== undefined) error.track = index;
        throw error;
      }
    });
    for (const { samples, at, gainDb } of audio) {
      const part = new Audio(samples, rate);
      try {
        timeline.addAudio(part, at, gainDb);
      } finally {
        part.free();
      }
    }
    return timeline;
  } finally {
    shared?.free();
    under.free();
  }
}

function from(sample) {
  mixer.seek(sample);
  waiting = 0;
  atEnd = false;
  allRendered = false;
  run();
}

function run() {
  if (running) return;
  running = true;
  turn.port2.postMessage(null);
}

/** Sends one chunk, or renders one sound, then lets messages in. */
function step() {
  running = false;
  if (!mixer) return;
  try {
    const position = mixer.position;
    const end = Math.min(position + CHUNK, mixer.samples);
    const wanted = !atEnd && waiting * CHUNK < AHEAD * rate;
    if (wanted && (allRendered || timeline.ready(position) >= end)) {
      const samples = new Float32Array(end - position);
      mixer.fill(samples);
      atEnd = end === mixer.samples;
      waiting += 1;
      worklet.postMessage({ epoch, position, samples, last: atEnd }, [
        samples.buffer,
      ]);
    } else if (!allRendered) {
      // Beyond what is wanted now too, so that all is there in time.
      allRendered = !timeline.renderNext(position);
    } else {
      return;
    }
    run();
  } catch (error) {
    const broken = [mixer, timeline];
    mixer = null;
    timeline = null;
    fail(error, epoch);
    // Last: a broken module throws here again.
    broken.forEach((part) => part.free());
  }
}

function fail(error, epoch) {
  const { message, track, event } = error;
  // What chiff did not refuse, broke it.
  const code = error.code ?? "panic";
  postMessage({ failed: { message, code, track, event }, epoch });
}
