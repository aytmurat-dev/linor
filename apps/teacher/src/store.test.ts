import { beforeEach, expect, test, vi } from "vitest";
import { hideNotice, showRoom, useStore } from "./store";
import { pc, snapshot } from "./testing";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
beforeEach(() => useStore.setState({ unlocking: null, notice: null, adminUnlocked: true }));

const locked = () => Promise.reject({ code: "admin_locked", params: {} });

test("a closed section asks for the password and tries again", async () => {
  const action = vi.fn(() => Promise.resolve()).mockImplementationOnce(locked);
  const result = useStore.getState().run(action);
  await vi.waitFor(() => expect(useStore.getState().unlocking).not.toBeNull());
  expect(useStore.getState().adminUnlocked).toBe(false);
  useStore.getState().unlocking?.done();
  expect(await result).toBe(true);
  expect(action).toHaveBeenCalledTimes(2);
});

test("refusing the password ends the action", async () => {
  const result = useStore.getState().run(locked);
  await vi.waitFor(() => expect(useStore.getState().unlocking).not.toBeNull());
  useStore.getState().unlocking?.cancelled();
  expect(await result).toBe(false);
});

test("errors show their parameters", async () => {
  const wait = () => Promise.reject({ code: "too_many_attempts", params: { seconds: 42 } });
  expect(await useStore.getState().run(wait)).toBe(false);
  expect(useStore.getState().notice?.text).toContain("42");
  const busy = () => Promise.reject({ code: "busy", params: { owner_name: "Karimov" } });
  await useStore.getState().run(busy);
  expect(useStore.getState().notice?.text).toContain("Karimov");
});

test("an error stays when another message comes", () => {
  useStore.setState({ notice: null, failure: null });
  const { notify } = useStore.getState();
  const shown = () => [useStore.getState().failure?.text, useStore.getState().notice?.text];
  notify("PC-01 failed", "error");
  notify("hand");
  notify("saved");
  expect(shown()).toEqual(["PC-01 failed", "saved"]);
  hideNotice(useStore.getState().failure!.id);
  expect(shown()).toEqual([undefined, "saved"]);
  // The same error twice is one message.
  notify("again", "error");
  notify("again", "error");
  expect(shown()).toEqual([undefined, "again"]);
});

test("a hand is told once", () => {
  const room = (...hands: (number | null)[]) =>
    snapshot({ pcs: hands.map((hand_ms, i) => pc({ agent_pk: `a${i}`, pc_name: `PC-${i}`, hand_ms })) });
  const notice = () => useStore.getState().notice?.text;
  useStore.setState({ snapshot: null });
  // What was there before the room was opened is not news.
  showRoom(room(1, null));
  expect(notice()).toBeUndefined();
  showRoom(room(1, 2));
  expect(notice()).toBe("PC-1 qo'l ko'tardi.");
  useStore.setState({ notice: null });
  showRoom(room(null, 2));
  expect(notice()).toBeUndefined();
});
