import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { thumbsOpen } from "./api";
import { putPicture, usePictures } from "./pictures";

const { channels } = vi.hoisted(() => ({ channels: [] as ((message: unknown) => void)[] }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => Promise.resolve()),
  Channel: class {
    constructor(onmessage: (message: unknown) => void) {
      channels.push(onmessage);
    }
  },
}));

const create = vi.fn();
const revoke = vi.fn();
beforeEach(() => {
  let n = 0;
  create.mockReset().mockImplementation(() => `blob:${++n}`);
  revoke.mockReset();
  Object.assign(URL, { createObjectURL: create, revokeObjectURL: revoke });
  usePictures.setState({}, true);
});
afterEach(() => void channels.splice(0));

test("a new picture frees the old one", () => {
  putPicture("a1", new Uint8Array([1]));
  putPicture("a2", new Uint8Array([2]));
  putPicture("a1", new Uint8Array([3]));
  expect(usePictures.getState()).toEqual({ a1: "blob:3", a2: "blob:2" });
  expect(revoke.mock.calls).toEqual([["blob:1"]]);
  putPicture("a1", new Uint8Array());
  putPicture("a1", new Uint8Array());
  expect(usePictures.getState()).toEqual({ a2: "blob:2" });
  expect(revoke).toHaveBeenCalledTimes(2);
});

test("both forms of a message", async () => {
  const put = vi.fn();
  await thumbsOpen(put);
  const key = new Uint8Array(32).fill(10);
  channels[0]!(new Uint8Array([...key, 7, 8]).buffer);
  channels[0]!({ agent_pk: "0a".repeat(32), jpeg_b64: btoa("\x07\x08") });
  channels[0]!(key.buffer);
  const got = put.mock.calls.map(([pk, jpeg]) => [pk, [...(jpeg as Uint8Array)]]);
  const pk = "0a".repeat(32);
  expect(got).toEqual([[pk, [7, 8]], [pk, [7, 8]], [pk, []]]);
});
