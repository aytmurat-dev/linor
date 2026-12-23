import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Native, type Message } from "./native";

function fakePort() {
  const listeners: Record<"message" | "end", ((value?: Message) => void)[]> = { message: [], end: [] };
  return {
    postMessage: vi.fn(),
    onMessage: { addListener: (f: () => void) => listeners.message.push(f) },
    onDisconnect: { addListener: (f: () => void) => listeners.end.push(f) },
    say: (message: Message) => listeners.message.forEach((f) => f(message)),
    end: () => listeners.end.forEach((f) => f()),
  };
}

let ports: ReturnType<typeof fakePort>[] = [];
const last = () => ports[ports.length - 1]!;

beforeEach(() => {
  vi.useFakeTimers();
  ports = [];
  vi.stubGlobal("chrome", {
    runtime: {
      connectNative: (name: string) => {
        expect(name).toBe("uz.linor.guard");
        ports.push(fakePort());
        return last();
      },
      getManifest: () => ({ version: "1.2.3" }),
    },
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("says hello and passes messages on", () => {
  const seen: Message[] = [];
  const native = new Native((m) => seen.push(m));
  native.connect();
  native.connect();
  expect(ports).toHaveLength(1);
  expect(last().postMessage).toHaveBeenCalledWith({ t: "hello", ext_ver: "1.2.3" });
  last().say({ t: "rules", version: 1 });
  expect(seen).toEqual([{ t: "rules", version: 1 }]);
});

test("waits longer after each failure and starts again after a success", () => {
  const native = new Native(() => {});
  native.connect();
  for (const seconds of [1, 2, 5, 10, 30, 30]) {
    const count = ports.length;
    last().say({ t: "error", code: "agent_down" });
    last().end();
    vi.advanceTimersByTime(seconds * 1000 - 1);
    expect(ports).toHaveLength(count);
    vi.advanceTimersByTime(1);
    expect(ports).toHaveLength(count + 1);
  }
  last().say({ t: "rules" });
  last().end();
  const count = ports.length;
  native.connect(); // the alarm does not wait
  expect(ports).toHaveLength(count + 1);
  vi.advanceTimersByTime(60_000);
  expect(ports).toHaveLength(count + 1);
});

test("an answer belongs to its question", async () => {
  const native = new Native(() => {});
  expect(await native.ask({ t: "check" })).toBeNull();
  native.connect();
  const first = native.ask({ t: "check", host: "a" });
  const second = native.ask({ t: "check", host: "b" });
  const rid = last().postMessage.mock.calls[2]?.[0].rid;
  last().say({ t: "re", rid, ok: true });
  expect(await second).toEqual({ t: "re", rid, ok: true });
  vi.advanceTimersByTime(2000);
  expect(await first).toBeNull();
  const third = native.ask({ t: "check" });
  last().end();
  expect(await third).toBeNull();
  expect(native.post({ t: "page" })).toBe(false);
});
