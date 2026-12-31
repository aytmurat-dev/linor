import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { RoomSnapshot } from "../api";
import { useStore } from "../store";
import { pc, snapshot } from "../testing";
import { Band, bandState } from "./Band";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null, asks: null };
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

test("everything that holds for the class ends in the band", async () => {
  show({ pcs: [pc({ locked: true }), pc({ agent_pk: "a2" })] });
  expect(screen.getByRole("status")).toHaveTextContent("Ekranlar qulf: 1");
  fireEvent.click(screen.getByRole("button", { name: "Hammasini ochish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lock_set", { targets: "all", on: false, text: "" }));
  act(() => useStore.setState({ snapshot: snapshot({ lesson, pcs: [pc()], demo, audio: true }) }));
  fireEvent.click(screen.getByRole("button", { name: "To'xtatish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("demo_stop"));
  fireEvent.click(screen.getByRole("button", { name: "Mikrofonni o'chirish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("audio_stop"));
});

test("the text on the locked screens is changed", async () => {
  show({ pcs: [pc({ locked: true }), pc({ agent_pk: "a2" })] });
  fireEvent.click(screen.getByRole("button", { name: "O'quvchi ekranidagi matn" }));
  const dialog = within(screen.getByRole("dialog"));
  expect(dialog.getByLabelText("Matn")).toHaveValue("Diqqat, o'qituvchini tinglang.");
  fireEvent.change(dialog.getByLabelText("Matn"), { target: { value: "Kitobni oching" } });
  fireEvent.click(dialog.getByRole("button", { name: "Saqlash" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lock_set", { targets: ["a1"], on: true, text: "Kitobni oching" }));
});

test("the sections, and what waits in them", () => {
  const request = { agent_pk: "a1", ts_ms: 0, pc_name: "PC-01", host: "a.uz", hard: null };
  show({ pcs: [pc({ hand_ms: 1 })], requests: [request] });
  const nav = within(screen.getByRole("navigation"));
  expect(nav.getAllByRole("button").map((x) => x.textContent)).toEqual([
    "O'rinlar",
    "Ekranlar",
    "Saytlar11 ta ruxsat so'rovi",
    "Dasturlar",
    "Fayllar",
    "Imtihon",
  ]);
  expect(nav.getByRole("button", { name: "Ekranlar" })).toHaveAttribute("aria-current", "page");
  fireEvent.click(nav.getByRole("button", { name: "Imtihon" }));
  expect(useStore.getState().page).toBe("exam");
  // The raised hand is seen on the screens, elsewhere it is told.
  expect(nav.getByRole("button", { name: /Ekranlar.*1 o'quvchi qo'l ko'tardi/ })).toBeInTheDocument();
  act(() => useStore.setState({ page: "quiz" }));
  expect(nav.getByRole("button", { name: "Imtihon" })).toHaveAttribute("aria-current", "page");
});

test("in the room of another teacher there is no band", () => {
  show({ lesson: { ...lesson, mine: false }, pcs: [pc()] });
  expect(screen.queryByRole("region")).toBeNull();
});
