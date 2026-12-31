// Only compiled: the types as a TypeScript page uses them.
import {
  ChiffPlayer,
  type ChiffError,
  type Piece,
  Session,
  Timeline,
  init,
  render,
} from "../src/index.js";

export async function play(context: AudioContext, piece: Piece) {
  await init();
  const samples: Float32Array = render({ note: {} }, 48000).samples;
  using session = new Session({ sample_rate: context.sampleRate });
  const held: number = session.render(piece.tracks[0]!).held;
  const timeline = new Timeline(context.sampleRate);
  timeline.addTrack(session, piece.tracks[0]!);
  const peak: number | undefined = timeline.measure()?.peak;
  const player = await ChiffPlayer.create(context, { wasm: "/chiff.wasm" });
  player.node.connect(context.destination);
  await player.load(piece).catch((error: ChiffError) => error.event);
  player.play();
  return { samples, held, peak, at: player.position };
}
