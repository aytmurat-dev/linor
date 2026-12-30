import { render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { Room } from "../api";
import { fit } from "../components/Tiles";
import { useStore } from "../store";
import { status } from "../testing";
import { RoomChooser } from "./RoomChooser";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const room = (name: string, over: Partial<Room> = {}): Room => ({
  room_id: name, name, active: 18, classes: [], online: 17, busy: null, ...over,
});

test("what is known of every room", async () => {
  const rooms = [
    room("A"),
    room("B", { busy: "Karimova Dilnoza" }),
    room("C", { online: 0 }),
    room("D", { online: null }),
    room("E", { active: 0, online: 0 }),
  ];
  vi.mocked(invoke).mockResolvedValue(rooms);
  useStore.setState({ status: status(), rooms: [], selectedRoom: null });
  render(<RoomChooser />);
  // The page asks by itself.
  const row = async (name: RegExp) => (await screen.findByRole("button", { name })).textContent;
  expect(await screen.findByRole("button", { name: /^A.*17 \/ 18.*Bo'sh.*Kirish$/ })).toBeInTheDocument();
  expect(await screen.findByRole("button", { name: /^B.*Band.*Karimova Dilnoza.*Ko'rish$/ })).toBeInTheDocument();
  expect(await row(/^C/)).toContain("Kompyuterlar o'chiq");
  // Reached only over the internet: nobody says that they are off.
  expect(await row(/^D/)).toBe("D18 ta kompyuter");
  expect(await row(/^E/)).toBe("E0 ta kompyuter");
});

test("the tiles of any room fit the box", () => {
  for (const count of [1, 7, 18, 40, 240, 1000]) {
    const { columns, width } = fit(count);
    const rows = Math.ceil(count / columns);
    expect(columns * width + (columns - 1) * width * 0.26).toBeLessThanOrEqual(132.01);
    expect(rows * width * 0.68 + (rows - 1) * width * 0.245).toBeLessThanOrEqual(48.01);
    expect(width).toBeGreaterThan(1);
  }
});
