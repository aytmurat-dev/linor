//! The microphone of the teacher (6.7). It lives outside the pages: another page does not stop it.
import { create } from "zustand";
import * as api from "./api";

// Not in the DOM types of TypeScript yet.
declare class MediaStreamTrackProcessor {
  constructor(init: { track: MediaStreamTrack });
  readable: ReadableStream<AudioData>;
}

const RATE = 48_000;
export const ENCODER: AudioEncoderConfig = {
  codec: "opus",
  sampleRate: RATE,
  numberOfChannels: 1,
  bitrate: 24_000,
};
const LEVEL_MS = 100;

/** Loudness from 0 to 1. */
export const useLevel = create<{ level: number }>()(() => ({ level: 0 }));

let release: (() => void) | undefined;
/** Grows with every start and stop: a microphone that opens too late is closed again. */
let latest = 0;

/** Opens the microphone and begins the voice for `targets`. `onLost`: it has stopped by itself. */
export async function micStart(targets: api.Targets, onLost: () => void): Promise<void> {
  const mine = ++latest;
  release?.();
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: true, noiseSuppression: true },
    });
  } catch (e) {
    console.error(e);
    throw { code: "microphone" } satisfies Partial<api.AppError>;
  }
  if (mine !== latest) {
    for (const t of stream.getTracks()) t.stop();
    return;
  }
  // The context turns every microphone into one channel of 48 kHz, as the encoder wants it.
  const context = new AudioContext({ sampleRate: RATE });
  const mono = new MediaStreamAudioDestinationNode(context, { channelCount: 1 });
  context.createMediaStreamSource(stream).connect(mono);
  const track = mono.stream.getAudioTracks()[0]!;

  const stop = () => {
    if (release !== stop) return;
    release = undefined;
    for (const t of stream.getTracks()) t.stop();
    // Ends the reading below too.
    track.stop();
    void context.close();
    if (encoder.state !== "closed") encoder.close();
    useLevel.setState({ level: 0 });
  };
  const lost = () => {
    if (release !== stop) return;
    stop();
    void api.audioStop();
    onLost();
  };
  // One after another: two calls at once could change places.
  let sending = Promise.resolve();
  const encoder = new AudioEncoder({
    output: (chunk) => {
      const packet = new Uint8Array(chunk.byteLength);
      chunk.copyTo(packet);
      // Refused when the lesson is over.
      sending = sending.then(() => api.audioPacket(packet)).catch(stop);
    },
    error: (e) => {
      console.error(e);
      lost();
    },
  });
  release = stop;
  stream.getAudioTracks()[0]!.onended = lost;
  try {
    encoder.configure(ENCODER);
    await api.audioStart(targets);
  } catch (e) {
    stop();
    throw e;
  }
  void pump(new MediaStreamTrackProcessor({ track }).readable.getReader(), encoder);
}

export async function micStop(): Promise<void> {
  latest++;
  release?.();
  await api.audioStop();
}

async function pump(reader: ReadableStreamDefaultReader<AudioData>, encoder: AudioEncoder) {
  let peak = 0;
  let shown = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return;
    if (encoder.state === "closed") return value.close();
    const samples = new Float32Array(value.numberOfFrames);
    value.copyTo(samples, { planeIndex: 0, format: "f32-planar" });
    peak = samples.reduce((max, s) => Math.max(max, Math.abs(s)), peak);
    encoder.encode(value);
    value.close();
    if (Date.now() - shown >= LEVEL_MS) {
      useLevel.setState({ level: Math.min(peak, 1) });
      [peak, shown] = [0, Date.now()];
    }
  }
}
