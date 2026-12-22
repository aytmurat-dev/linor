import { beforeEach, expect, test, vi } from "vitest";
import { useStore } from "./store";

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
