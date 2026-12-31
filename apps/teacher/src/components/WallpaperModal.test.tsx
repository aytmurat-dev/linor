import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { LessonInfo, WallpaperInfo } from "../api";
import { RoomPage } from "../pages/RoomPage";
import { useStore } from "../store";
import { pc, snapshot } from "../testing";
import { toJpeg } from "../wallpaper";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => undefined) }),
}));
vi.mock("../wallpaper", () => ({ toJpeg: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const lesson: LessonInfo = { lesson_id: "l", mine: true, owner_name: null, started_ms: 1, class: null, asks: null };
const SET = { sha256: "aa", size: 9, set_ms: 1, style: "fill" as const, by: "Dilnoza" };
let info: WallpaperInfo;

beforeEach(() => {
  info = { now: null, previous: false, have: 0, connected: 1, old: 0, admins: 0 };
  URL.createObjectURL = vi.fn(() => "blob:picture");
  URL.revokeObjectURL = vi.fn();
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation((name, args) => {
      if (name === "wallpaper_set") info = { ...info, now: SET, have: 1 };
      if (name === "wallpaper_restyle") info = { ...info, now: { ...SET, ...(args as object) } };
      if (name === "wallpaper_picture") return Promise.resolve(new ArrayBuffer(3));
      return Promise.resolve(name === "wallpaper_info" ? info : []);
    });
  useStore.setState({ page: "room", selectedRoom: "r1", selection: [], notice: null, snapshot: snapshot({ lesson, pcs: [pc()] }) });
});
afterEach(() => vi.clearAllMocks());

const button = (name: string) => screen.getByRole("button", { name });
const calls = (name: string) => vi.mocked(invoke).mock.calls.filter(([n]) => n === name);
const choose = async () => {
  const file = new File(["x"], "a.png", { type: "image/png" });
  await act(async () => fireEvent.change(screen.getByLabelText("Rasm tanlash", { selector: "input" }), { target: { files: [file] } }));
};
/** Nobody is chosen: it is for the whole room. */
const open = async () => {
  render(<RoomPage roomId="r1" />);
  await act(async () => fireEvent.click(button("Fon rasmi")));
};

test("the picture of the room is chosen, placed and taken away", async () => {
  await open();
  expect(screen.getByText("Butun xonaga: 1 ta kompyuter.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Rasmni olib tashlash" })).toBeNull();
  vi.mocked(toJpeg).mockResolvedValue(new Uint8Array([1, 2]));
  await choose();
  expect(calls("wallpaper_set")).toEqual([["wallpaper_set", new Uint8Array([1, 2]), { headers: { style: "fill" } }]]);
  expect(screen.getByRole("img", { name: "Fon rasmi" })).toHaveAttribute("src", "blob:picture");
  expect(screen.getByText(/Qo'ydi: Dilnoza/)).toBeInTheDocument();
  await act(async () => fireEvent.click(button("Butun sig'dirish")));
  expect(button("Butun sig'dirish")).toHaveAttribute("aria-pressed", "true");
  await act(async () => fireEvent.click(button("Rasmni olib tashlash")));
  expect(calls("wallpaper_remove")).toHaveLength(1);
});

test("a file that is not a picture changes nothing", async () => {
  await open();
  vi.mocked(toJpeg).mockRejectedValue(new Error("no picture"));
  await choose();
  expect(calls("wallpaper_set")).toHaveLength(0);
  expect(useStore.getState().notice?.kind).toBe("error");
});

test("without a lesson the picture is not changed", async () => {
  useStore.setState({ snapshot: snapshot({ lesson: null, pcs: [pc()] }) });
  render(<RoomPage roomId="r1" />);
  expect(button("Fon rasmi")).toBeDisabled();
  await act(async () => undefined);
});
