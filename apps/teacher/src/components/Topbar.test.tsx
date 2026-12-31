import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { pc, snapshot, status } from "../testing";
import { Topbar } from "./Topbar";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve([])) }));

test("the sections; the administration only for those who have it", () => {
  useStore.setState({ status: status({ access: "none" }), page: "room" });
  const { rerender } = render(<Topbar />);
  const item = (name: string) => screen.queryByRole("button", { name });
  expect(item("Boshqaruv")).toBeNull();
  fireEvent.click(item("Tarix")!);
  expect(useStore.getState().page).toBe("history");
  expect(item("Tarix")).toHaveAttribute("aria-current", "page");
  act(() => useStore.setState({ status: status({ access: "owner" }) }));
  rerender(<Topbar />);
  fireEvent.click(item("Boshqaruv")!);
  expect(useStore.getState().page).toBe("admin");
});

test("the room of another teacher has no sections, and every other room has a way out", async () => {
  const room = { room_id: "r1", name: "9-xona", active: 1, classes: [], online: 0, busy: null };
  const lesson = { lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: null };
  useStore.setState({ status: status(), page: "room", rooms: [room], selectedRoom: "r1", snapshot: snapshot({ lesson, pcs: [pc()] }) });
  render(<Topbar />);
  const item = (name: string) => screen.queryByRole("button", { name });
  expect(item("Xonadan chiqish")).toBeNull();
  // The administration must not become a dead end; the other pages have an arrow of their own.
  act(() => useStore.setState({ page: "settings" }));
  expect(item("Orqaga")).toBeNull();
  act(() => useStore.setState({ page: "admin" }));
  fireEvent.click(item("Orqaga")!);
  expect(useStore.getState().page).toBe("room");
  act(() => useStore.setState({ page: "room", snapshot: snapshot() }));
  expect(item("9-xona")).toBeNull();
  fireEvent.click(item("Xonadan chiqish")!);
  await waitFor(() => expect(useStore.getState().selectedRoom).toBeNull());
});
