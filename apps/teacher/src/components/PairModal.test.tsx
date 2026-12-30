import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { PairModal } from "./PairModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
const { listen } = await import("@tauri-apps/api/event");
const { invoke } = await import("@tauri-apps/api/core");

test("a code counts down and ends with the window", async () => {
  vi.useFakeTimers();
  vi.mocked(invoke).mockImplementation((name) =>
    Promise.resolve(name === "pair_start" ? { code: "ABCD-2345", until_ms: Date.now() + 600_000 } : undefined),
  );
  useStore.setState({ rooms: [{ room_id: "r1", name: "9-xona", active: 0, classes: [], online: 0, busy: null }], selectedRoom: "r1" });
  const { unmount } = render(<PairModal onClose={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: "Kod yaratish" }));
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(invoke).toHaveBeenCalledWith("pair_start", { roomId: "r1" });
  expect(screen.getByText("ABCD-2345")).toBeInTheDocument();
  expect(screen.getByText(/10:00/)).toBeInTheDocument();
  await act(() => vi.advanceTimersByTimeAsync(61_000));
  expect(screen.getByText(/8:59/)).toBeInTheDocument();
  const full = vi.mocked(listen).mock.calls.find(([name]) => name === "pair_full")![1];
  act(() => full({ event: "pair_full", id: 1, payload: null }));
  expect(screen.getByRole("alert")).toHaveTextContent("Yangi kod yarating");
  fireEvent.click(screen.getByRole("button", { name: "Yangi kod" }));
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(screen.queryByRole("alert")).toBeNull();
  await act(() => vi.advanceTimersByTimeAsync(600_000));
  expect(screen.queryByText("ABCD-2345")).toBeNull();
  expect(screen.getByRole("alert")).toBeInTheDocument();
  unmount();
  expect(invoke).toHaveBeenLastCalledWith("pair_stop");
  vi.useRealTimers();
});
