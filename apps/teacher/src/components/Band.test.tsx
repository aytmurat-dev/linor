import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { RoomSnapshot } from "../api";
import { useStore } from "../store";
import { pc, snapshot } from "../testing";
import { Band, bandState } from "./Band";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null, asks: false };
const demo = { mode: "full" as const, shown: 1, targets: 1, level: 1, kbps: 0 };
const show = (over: Partial<RoomSnapshot>) => {
  useStore.setState({ page: "room", snapshot: snapshot({ lesson, ...over }) });
  render(<Band />);
};

beforeEach(() => vi.mocked(invoke).mockReset().mockResolvedValue([]));

test("the band says what most computers do", () => {
  const locked = pc({ locked: true });
  expect(bandState(snapshot({ pcs: [locked, pc()] }))).toBe("free");
  // A computer that is off does not count.
  expect(bandState(snapshot({ pcs: [locked, pc({ connected: false })] }))).toBe("lock");
  expect(bandState(snapshot({ pcs: [pc({ connected: false })] }))).toBe("free");
  expect(bandState(snapshot({ pcs: [locked], demo }))).toBe("show");
});

test("free work ends the demonstration and opens every screen", async () => {
  show({ pcs: [pc({ locked: true })], demo });
  fireEvent.click(screen.getByRole("button", { name: "Erkin ish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lock_set", { targets: "all", on: false, text: "" }));
  expect(invoke).toHaveBeenCalledWith("demo_stop");
});

test("without the room there is no band", () => {
  show({ lesson: null, pcs: [pc()] });
  expect(screen.queryByRole("region")).toBeNull();
});
