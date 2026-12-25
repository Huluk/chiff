// Plays the chunks the worker renders (player.js), on the audio thread.

/** Seconds in which sound that breaks off or sets in within a piece fades. */
const FADE = 0.005;
/** Blocks between two messages about the position. */
const REPORT = 8;

class ChiffPlayerProcessor extends AudioWorkletProcessor {
  #open = true;
  #worker = null;
  #epoch = 0;
  #playing = false;
  /** The next sample to play, in the piece. */
  #position = 0;
  #chunks = [];
  /** Samples of the first chunk already played. */
  #used = 0;
  #sounding = false;
  /** The last sample played, and what is left of it once broken off. */
  #last = 0;
  #tail = 0;
  #gain = 1;
  #blocks = 0;

  constructor() {
    super();
    this.port.onmessage = ({ data }) => {
      if (data.close) {
        this.#open = false;
      } else if (data.samples) {
        this.#worker?.close();
        this.#worker = data.samples;
        this.#worker.onmessage = ({ data }) => this.#receive(data);
      } else {
        // Its first chunk may have come first.
        if (data.epoch > this.#epoch) this.#begin(data.epoch, data.position);
        if (this.#playing && !data.playing) this.#report(false);
        this.#playing = data.playing;
      }
    };
  }

  #begin(epoch, position) {
    this.#breakOff();
    this.#epoch = epoch;
    this.#position = position;
    this.#chunks = [];
    this.#used = 0;
  }

  #receive(chunk) {
    if (chunk.epoch < this.#epoch) return;
    if (chunk.epoch > this.#epoch) {
      this.#begin(chunk.epoch, chunk.position);
      // Until the player says so.
      this.#playing = false;
    }
    this.#chunks.push(chunk);
  }

  #breakOff() {
    if (this.#sounding) this.#tail += this.#last;
    this.#sounding = false;
    this.#last = 0;
  }

  process(_inputs, [[out]]) {
    const fade = 1 / (FADE * sampleRate);
    let ended = false;
    let i = 0;
    while (this.#playing && i < out.length && this.#chunks.length) {
      const [{ samples, last }] = this.#chunks;
      if (!this.#sounding) {
        this.#sounding = true;
        this.#gain = this.#position === 0 ? 1 : 0;
      }
      const count = Math.min(out.length - i, samples.length - this.#used);
      for (let n = 0; n < count; n++) {
        out[i + n] = samples[this.#used + n] * this.#gain;
        if (this.#gain < 1) this.#gain = Math.min(1, this.#gain + fade);
      }
      i += count;
      this.#used += count;
      this.#position += count;
      if (count) this.#last = out[i - 1];
      if (this.#used === samples.length) {
        this.#chunks.shift();
        this.#used = 0;
        this.#worker.postMessage({ epoch: this.#epoch });
        if (last) {
          this.#playing = false;
          ended = true;
        }
      }
    }
    if (i < out.length) this.#breakOff();
    if (this.#tail !== 0) {
      // Where the sound broke off, its last value dies away.
      for (let n = this.#sounding ? 0 : i; n < out.length; n++) {
        this.#tail *= 1 - 3 * fade;
        out[n] += this.#tail;
      }
      if (Math.abs(this.#tail) < 1e-5) this.#tail = 0;
    }
    this.#blocks += 1;
    if (ended || (this.#playing && this.#blocks % REPORT === 0)) {
      this.#report(ended);
    }
    return this.#open;
  }

  #report(ended) {
    this.port.postMessage({
      epoch: this.#epoch,
      position: this.#position,
      ended,
    });
  }
}

registerProcessor("chiff-player", ChiffPlayerProcessor);
