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

test("only the one room opens by itself, and another room gives the first one back", async () => {
  const { invoke } = await import("@tauri-apps/api/core");
  const list = [{ room_id: "r1", name: "1", active: 1, classes: [], online: 0, busy: null }, { room_id: "r2", name: "2", active: 1, classes: [], online: 0, busy: null }];
  let rooms = list;
  let state = snapshot({ room_id: "r1", lesson: null });
  const calls: unknown[] = [];
  vi.mocked(invoke).mockImplementation((command, args) => {
    if (command === "room_select" || command === "lesson_end") calls.push(args ?? command);
    const answers: Record<string, unknown> = {
      room_list: rooms, settings_get: { lang: "uz-Latn", my_name: "" }, app_status: { admin_unlocked: false }, lesson_end: [],
    };
    if (command === "room_state") return Promise.resolve(calls.length === 0 ? null : state);
    return Promise.resolve(answers[command]);
  });
  useStore.setState({ selectedRoom: null, leftRoom: false, snapshot: null });
  await useStore.getState().refresh();
  expect(calls).toEqual([]);
  rooms = list.slice(0, 1);
  await useStore.getState().refresh();
  expect(calls).toEqual([{ roomId: "r1" }]);

  const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 1, class: null, asks: null };
  state = snapshot({ room_id: "r1", lesson });
  await useStore.getState().selectRoom("r1");
  await useStore.getState().selectRoom("r2");
  expect(calls.slice(2)).toEqual(["lesson_end", { roomId: null }, { roomId: "r2" }]);
});
