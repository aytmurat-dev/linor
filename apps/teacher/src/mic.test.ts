import { beforeEach, expect, test, vi } from "vitest";
import { ENCODER, micStart, micStop, useLevel } from "./mic";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const configure = vi.fn();
let pieces: number;
let mic: { stop: ReturnType<typeof vi.fn>; onended?: () => void };
let refuse: string | undefined;
let sent: unknown[];

const piece = {
  numberOfFrames: 2,
  copyTo: (to: Float32Array) => to.set([0.25, -0.5]),
  close: () => undefined,
};

beforeEach(() => {
  configure.mockReset();
  [pieces, mic, refuse, sent] = [3, { stop: vi.fn() }, undefined, []];
  vi.mocked(invoke).mockReset().mockImplementation((command, body) => {
    if (command === refuse) return Promise.reject({ code: "no_lesson", params: {} });
    if (command === "audio_packet") sent.push(body);
    return Promise.resolve();
  });
  const stream = { getTracks: () => [mic], getAudioTracks: () => [mic] };
  vi.stubGlobal("navigator", { mediaDevices: { getUserMedia: vi.fn(() => Promise.resolve(stream)) } });
  vi.stubGlobal(
    "AudioContext",
    class {
      createMediaStreamSource = () => ({ connect: () => undefined });
      close = () => Promise.resolve();
    },
  );
  vi.stubGlobal(
    "MediaStreamAudioDestinationNode",
    class {
      stream = { getAudioTracks: () => [{ stop: () => undefined }] };
    },
  );
  vi.stubGlobal(
    "MediaStreamTrackProcessor",
    class {
      readable = {
        getReader: () => ({
          // Then silent for ever.
          read: () => (pieces-- > 0 ? Promise.resolve({ done: false, value: piece }) : new Promise(() => undefined)),
        }),
      };
    },
  );
  vi.stubGlobal(
    "AudioEncoder",
    class {
      state = "configured";
      constructor(private init: { output: (chunk: unknown) => void }) {}
      configure = configure;
      close = () => (this.state = "closed");
      encode = () => this.init.output({ byteLength: 1, copyTo: (to: Uint8Array) => to.set([7]) });
    },
  );
});
const lost = vi.fn();

test("the voice is one channel of Opus and goes to the backend", async () => {
  await micStart(["a1"], lost);
  expect(configure).toHaveBeenCalledWith(ENCODER);
  expect(ENCODER).toEqual({ codec: "opus", sampleRate: 48_000, numberOfChannels: 1, bitrate: 24_000 });
  expect(navigator.mediaDevices.getUserMedia).toHaveBeenCalledWith({
    audio: { echoCancellation: true, noiseSuppression: true },
  });
  expect(invoke).toHaveBeenCalledWith("audio_start", { targets: ["a1"] });
  await vi.waitFor(() => expect(sent).toEqual(Array(3).fill(new Uint8Array([7]))));
  expect(useLevel.getState().level).toBe(0.5);
  await micStop();
  expect(mic.stop).toHaveBeenCalled();
  expect(invoke).toHaveBeenCalledWith("audio_stop");
  expect(useLevel.getState().level).toBe(0);
});

test("two starts at once leave one microphone, and a stop closes it", async () => {
  const opened: (typeof mic)[] = [];
  vi.mocked(navigator.mediaDevices.getUserMedia).mockImplementation(() => {
    const track = { stop: vi.fn() };
    opened.push(track);
    return Promise.resolve({ getTracks: () => [track], getAudioTracks: () => [track] } as unknown as MediaStream);
  });
  await Promise.all([micStart(["a1"], lost), micStart(["a1"], lost)]);
  expect(opened.map((track) => track.stop.mock.calls.length)).toEqual([1, 0]);
  expect(vi.mocked(invoke).mock.calls.filter(([name]) => name === "audio_start")).toHaveLength(1);
  await micStop();
  expect(opened[1]!.stop).toHaveBeenCalled();

  const late = micStart(["a1"], lost);
  await micStop();
  await late;
  expect(opened[2]!.stop).toHaveBeenCalled();
});

test("the end of the lesson releases the microphone", async () => {
  refuse = "audio_packet";
  await micStart(["a1"], lost);
  await vi.waitFor(() => expect(mic.stop).toHaveBeenCalled());
  expect(lost).not.toHaveBeenCalled();
});

test("without a lesson or a microphone nothing stays open", async () => {
  refuse = "audio_start";
  await expect(micStart(["a1"], lost)).rejects.toMatchObject({ code: "no_lesson" });
  expect(mic.stop).toHaveBeenCalled();
  vi.mocked(navigator.mediaDevices.getUserMedia).mockRejectedValue(new Error("denied"));
  await expect(micStart(["a1"], lost)).rejects.toMatchObject({ code: "microphone" });
});

test("a microphone that is pulled out ends the voice", async () => {
  await micStart(["a1"], lost);
  mic.onended!();
  expect(lost).toHaveBeenCalledOnce();
  expect(invoke).toHaveBeenCalledWith("audio_stop");
});
