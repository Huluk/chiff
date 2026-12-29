// A player on the page's side: it holds no samples, it tells the worker
// (worker.js, renders) and the worklet (worklet.js, plays) what to do. The
// two pass the samples between them on a channel of their own.
//
// Every load and seek starts a new epoch, a number that messages carry, so
// that what was sent before it is told apart and dropped.

/** Codes of failures after which the worker is of no more use. */
const BROKEN = ["panic", "not_loaded"];

export class ChiffPlayer extends EventTarget {
  static async create(context, { wasm } = {}) {
    await context.audioWorklet.addModule(
      new URL("./worklet.js", import.meta.url),
    );
    return new ChiffPlayer(context, wasm);
  }

  #rate;
  #wasm;
  #worker = null;
  #loading = null;
  #epoch = 0;
  #samples = 0;
  #leadIn = 0;
  #position = 0;
  #playing = false;

  constructor(context, wasm) {
    super();
    this.#rate = context.sampleRate;
    this.#wasm = wasm && new URL(wasm, globalThis.location?.href).href;
    this.node = new AudioWorkletNode(context, "chiff-player", {
      numberOfInputs: 0,
      outputChannelCount: [1],
    });
    this.node.port.onmessage = ({ data }) => this.#heard(data);
    // At once, so that the module is there for the first piece.
    this.#worker = this.#start();
  }

  get playing() {
    return this.#playing;
  }

  get position() {
    return this.#position / this.#rate;
  }

  get duration() {
    return this.#samples / this.#rate;
  }

  get leadIn() {
    return this.#leadIn / this.#rate;
  }

  load(piece) {
    this.#overtake();
    this.#playing = false;
    this.#samples = 0;
    this.#leadIn = 0;
    this.#go(0);
    this.#worker ??= this.#start();
    return new Promise((resolve, reject) => {
      this.#loading = { resolve, reject };
      try {
        this.#worker.postMessage({ load: piece, epoch: this.#epoch });
      } catch (error) {
        // A piece that cannot be cloned.
        this.#loading = null;
        reject(error);
      }
    });
  }

  play() {
    if (!this.#samples || this.#playing) return;
    if (this.#position >= this.#samples) this.seek(0);
    this.#playing = true;
    this.#tell();
  }

  pause() {
    this.#playing = false;
    this.#tell();
  }

  seek(seconds) {
    if (!this.#samples) return;
    const sample = Math.round(seconds * this.#rate) || 0;
    this.#go(Math.min(Math.max(sample, 0), this.#samples));
    this.#worker.postMessage({ seek: this.#position, epoch: this.#epoch });
  }

  close() {
    this.#overtake();
    this.#stop();
    this.node.port.postMessage({ close: true });
    this.node.disconnect();
  }

  #go(sample) {
    this.#epoch += 1;
    this.#position = sample;
    this.#tell();
  }

  #tell() {
    this.node.port.postMessage({
      epoch: this.#epoch,
      position: this.#position,
      playing: this.#playing,
    });
  }

  #overtake() {
    this.#loading?.reject(
      new DOMException("another piece was loaded", "AbortError"),
    );
    this.#loading = null;
  }

  #start() {
    const worker = new Worker(new URL("./worker.js", import.meta.url), {
      type: "module",
    });
    const { port1, port2 } = new MessageChannel();
    this.node.port.postMessage({ samples: port1 }, [port1]);
    worker.postMessage(
      { start: { wasm: this.#wasm, rate: this.#rate }, samples: port2 },
      [port2],
    );
    worker.onmessage = ({ data }) => this.#answered(data);
    worker.onerror = (event) => {
      event.preventDefault();
      const says = event.message || "the worker did not start";
      this.#failed({ message: says, code: "not_loaded" });
    };
    return worker;
  }

  #stop() {
    this.#worker?.terminate();
    this.#worker = null;
    this.#samples = 0;
    this.#leadIn = 0;
    this.#playing = false;
    this.#go(0);
  }

  /** From the worker: a piece planned, or a failure. */
  #answered({ loaded, leadIn, failed, epoch }) {
    if (failed) {
      // One of a piece no longer wanted matters only if the module broke.
      if (BROKEN.includes(failed.code) || epoch === this.#epoch || !this.#loading) {
        this.#failed(failed);
      }
    } else if (epoch === this.#epoch) {
      this.#samples = loaded;
      this.#leadIn = leadIn;
      this.#loading?.resolve();
      this.#loading = null;
    }
  }

  #failed({ message, ...rest }) {
    const error = Object.assign(new Error(message), rest);
    error.name = "ChiffError";
    // Broken WebAssembly stays broken: the next load starts another.
    if (BROKEN.includes(error.code)) this.#stop();
    if (this.#loading) {
      this.#loading.reject(error);
      this.#loading = null;
    } else {
      this.#samples = 0;
    this.#leadIn = 0;
      this.#playing = false;
      this.#go(0);
      const event = new Event("error");
      event.error = error;
      this.dispatchEvent(event);
    }
  }

  /** From the worklet: how far it has played. */
  #heard({ epoch, position, ended }) {
    if (epoch !== this.#epoch) return;
    this.#position = position;
    if (ended) {
      this.#playing = false;
      this.dispatchEvent(new Event("ended"));
    }
  }
}
