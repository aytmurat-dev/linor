//! Plays the voice of the teacher (6.7).
import { toBytes, type TileBuffer } from "@linor/ui-kit";

/** The voice begins so much later: packets do not come evenly. */
export const BUFFER_S = 0.1;
/** A longer queue is thrown away. */
export const MAX_DELAY_S = 0.5;
const PACKET_US = 20_000;

/** Returns the function that takes the Opus packets. */
export function createPlayer(): (packet: TileBuffer) => void {
  const context = new AudioContext({ sampleRate: 48_000, latencyHint: "interactive" });
  const queue = new Set<AudioBufferSourceNode>();
  /** Time when the last queued piece ends. */
  let end = 0;
  let timestamp = 0;

  const play = (data: AudioData) => {
    const buffer = context.createBuffer(1, data.numberOfFrames, data.sampleRate);
    const samples = new Float32Array(data.numberOfFrames);
    data.copyTo(samples, { planeIndex: 0, format: "f32-planar" });
    data.close();
    buffer.copyToChannel(samples, 0);
    if (end - context.currentTime > MAX_DELAY_S) {
      for (const source of queue) source.stop();
      queue.clear();
      end = 0;
    }
    // At the beginning, after a pause and after a thrown queue.
    if (end < context.currentTime) end = context.currentTime + BUFFER_S;
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(context.destination);
    source.onended = () => queue.delete(source);
    source.start(end);
    queue.add(source);
    end += buffer.duration;
  };

  const open = () => {
    const decoder = new AudioDecoder({ output: play, error: (e) => console.error(e) });
    decoder.configure({ codec: "opus", sampleRate: 48_000, numberOfChannels: 1 });
    return decoder;
  };
  let decoder = open();

  return (packet) => {
    // A broken packet closes the decoder.
    if (decoder.state === "closed") decoder = open();
    timestamp += PACKET_US;
    decoder.decode(new EncodedAudioChunk({ type: "key", timestamp, data: toBytes(packet) }));
  };
}
