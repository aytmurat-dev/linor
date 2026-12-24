import { beforeEach, expect, test, vi } from "vitest";
import { BUFFER_S, createPlayer, MAX_DELAY_S } from "./player";

const PIECE_S = 0.02;
let now = 0;
let started: number[] = [];
let stopped = 0;
let decoders: { state: string }[] = [];

class FakeContext {
  destination = {};
  get currentTime() {
    return now;
  }
  createBuffer = () => ({ duration: PIECE_S, copyToChannel: () => undefined });
  createBufferSource = () => ({
    connect: () => undefined,
    start: (at: number) => started.push(at),
    stop: () => stopped++,
  });
}
class FakeDecoder {
  state = "configured";
  output: (data: unknown) => void;
  constructor(init: { output: (data: unknown) => void }) {
    this.output = init.output;
    decoders.push(this);
  }
  configure = vi.fn();
  decode = () =>
    this.output({ numberOfFrames: 960, sampleRate: 48_000, copyTo: () => undefined, close: () => undefined });
}

beforeEach(() => {
  [now, started, stopped, decoders] = [0, [], 0, []];
  vi.stubGlobal("AudioContext", FakeContext);
  vi.stubGlobal("AudioDecoder", FakeDecoder);
  vi.stubGlobal("EncodedAudioChunk", class {});
});
const packet = new ArrayBuffer(3);

test("the voice begins after the buffer and again after a pause", () => {
  const push = createPlayer();
  now = 1;
  push(packet);
  push(packet);
  expect(started[0]).toBeCloseTo(1 + BUFFER_S);
  expect(started[1]).toBeCloseTo(1 + BUFFER_S + PIECE_S);
  now = 5;
  push(packet);
  expect(started[2]).toBeCloseTo(5 + BUFFER_S);
  expect(stopped).toBe(0);
});

test("a long queue is thrown away", () => {
  const push = createPlayer();
  for (let i = 0; i < 200; i++) {
    push(packet);
    expect(started.at(-1)!).toBeLessThanOrEqual(MAX_DELAY_S + PIECE_S);
  }
  expect(stopped).toBeGreaterThan(0);
});

test("a closed decoder is replaced", () => {
  const push = createPlayer();
  push(packet);
  decoders[0]!.state = "closed";
  push(packet);
  expect(decoders).toHaveLength(2);
  expect(started).toHaveLength(2);
});
