import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { Message } from "./native";
import { Navigation } from "./nav";

const update = vi.fn(async () => undefined);
let answer: (message: Message) => Promise<Message | null>;
const ask = vi.fn((message: Message) => answer(message));

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  answer = async () => ({ t: "re", ok: true, action: "allow", reason: "" });
  vi.stubGlobal("chrome", {
    tabs: { update },
    runtime: { getURL: (path: string) => `chrome-extension://id${path}` },
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("a blocked page is replaced", async () => {
  answer = async () => ({ t: "re", ok: true, action: "block", reason: "hard_cat:games" });
  await new Navigation({ ask }).check(3, "https://www.a.uz/x?secret=1");
  expect(ask).toHaveBeenCalledWith({ t: "check", host: "www.a.uz", path: "/x" });
  const url = "chrome-extension://id/blocked.html?h=www.a.uz&r=hard_cat%3Agames";
  expect(update).toHaveBeenCalledWith(3, { url });
});

test("an allowed host is asked again after 30 seconds or new rules", async () => {
  const nav = new Navigation({ ask });
  await nav.check(1, "https://a.uz/1");
  await nav.check(1, "https://a.uz/2");
  expect(ask).toHaveBeenCalledTimes(1);
  await nav.check(1, "https://b.uz/");
  expect(ask).toHaveBeenCalledTimes(2);
  vi.advanceTimersByTime(30_000);
  await nav.check(1, "https://a.uz/1");
  expect(ask).toHaveBeenCalledTimes(3);
  nav.setRules([]);
  await nav.check(1, "https://a.uz/1");
  expect(ask).toHaveBeenCalledTimes(4);
  expect(update).not.toHaveBeenCalled();
});

test("path rules work without the agent and in spite of the cache", async () => {
  const nav = new Navigation({ ask });
  nav.setRules(["a.uz/shorts"]);
  await nav.check(1, "https://a.uz/");
  await nav.check(1, "https://a.uz/shorts/1");
  expect(ask).toHaveBeenCalledTimes(1);
  const url = "chrome-extension://id/blocked.html?h=a.uz&r=path%3Ashorts";
  expect(update).toHaveBeenCalledExactlyOnceWith(1, { url });
});

test("without an answer the page stays open and is not remembered", async () => {
  answer = async () => null;
  const nav = new Navigation({ ask });
  await nav.check(1, "https://a.uz/");
  await nav.check(1, "https://a.uz/");
  expect(ask).toHaveBeenCalledTimes(2);
  expect(update).not.toHaveBeenCalled();
});

test("the way back and the page that is allowed later", async () => {
  const nav = new Navigation({ ask });
  await nav.check(1, "https://a.uz/form");
  expect(await nav.retry(1)).toBe(false);
  answer = async () => ({ t: "re", ok: true, action: "block", reason: "lesson" });
  await nav.check(1, "https://b.uz/x");
  expect(nav.before(1)).toBe("https://a.uz/form");
  expect(await nav.retry(1)).toBe(false);
  answer = async () => ({ t: "re", ok: true, action: "allow" });
  expect(await nav.retry(1)).toBe(true);
  expect(update).toHaveBeenLastCalledWith(1, { url: "https://b.uz/x" });
  nav.forget(1);
  expect(nav.before(1)).toBeUndefined();
});

test("a late answer does not touch the next page", async () => {
  let finish: (answer: Message) => void = () => {};
  answer = () => new Promise((resolve) => (finish = resolve));
  const nav = new Navigation({ ask });
  const first = nav.check(1, "https://a.uz/");
  await nav.check(1, "chrome://newtab/");
  finish({ t: "re", ok: true, action: "block", reason: "base" });
  await first;
  expect(update).not.toHaveBeenCalled();
});
