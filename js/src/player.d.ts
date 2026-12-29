import type { Json } from "../wasm/chiff.js";

/** A piece to play, on one time axis in µs. */
export interface Piece {
  /** Tracks as chiff's JSON describes them (doc/dev/json.md). */
  tracks: Json[];
  /** A4 and tuning; the sample rate is the audio context's. */
  session?: { a4_hz?: number; tuning?: object };
  /** The rubato all tracks are played in, taken from `tracks[from]`. */
  rubato?: {
    from: number;
    strength: number;
    slow_ending?: boolean;
    melody_lead?: number;
  };
  /** Finished mono audio at the context's rate, played as it is. */
  audio?: { samples: Float32Array; at?: number; gainDb?: number }[];
}

export interface PlayerOptions {
  /** Where the WebAssembly module is, if not beside this package's code. */
  wasm?: string | URL;
}

/**
 * Plays pieces in a page: a worker renders them, ahead of an AudioWorklet
 * that plays. Events: "ended" where a piece is over, "error" (its `error`)
 * where rendering failed once loaded.
 */
export class ChiffPlayer extends EventTarget {
  private constructor();
  /** A player for `context`, connected to nothing yet. */
  static create(
    context: BaseAudioContext,
    options?: PlayerOptions,
  ): Promise<ChiffPlayer>;
  /** Mono: connect it to the context's destination, or to effects. */
  readonly node: AudioWorkletNode;
  /**
   * Loads a piece in place of the one before and stops at its start.
   * Rejects with a `ChiffError` for a piece chiff refuses; the player then
   * holds none. A load overtaken by another rejects with an `AbortError`.
   */
  load(piece: Piece): Promise<void>;
  /** Plays from `position`, from the start if at the end. */
  play(): void;
  pause(): void;
  /** Goes to a time in seconds, playing on if playing. */
  seek(seconds: number): void;
  readonly playing: boolean;
  /** Seconds into the piece, as last heard of from the audio thread. */
  readonly position: number;
  /** Seconds, the last note's release included; 0 without a piece. */
  readonly duration: number;
  /**
   * Seconds into the piece at which its 0:00 falls, so that its first notes are
   * heard on time; 0 without a piece.
   */
  readonly leadIn: number;
  /** Ends the worker and disconnects the node. */
  close(): void;
}
