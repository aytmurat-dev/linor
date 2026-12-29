import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { status } from "../testing";
import { Topbar } from "./Topbar";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

test("the sections; the administration only for those who have it", () => {
  useStore.setState({ status: status({ access: "none" }), page: "room" });
  const { rerender } = render(<Topbar />);
  const item = (name: string) => screen.queryByRole("button", { name });
  expect(item("Xona")).toHaveAttribute("aria-current", "page");
  expect(item("Boshqaruv")).toBeNull();
  fireEvent.click(item("Tarix")!);
  expect(useStore.getState().page).toBe("reports");
  act(() => useStore.setState({ status: status({ access: "owner" }), adminUnlocked: false }));
  rerender(<Topbar />);
  // The password comes first.
  fireEvent.click(item("Boshqaruv")!);
  expect(useStore.getState().page).toBe("reports");
  expect(useStore.getState().unlocking).not.toBeNull();
});
