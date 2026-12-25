import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { snapshot } from "../testing";
import { OnAir } from "./OnAir";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve([])), Channel: class {} }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
const { invoke } = await import("@tauri-apps/api/core");

test("what the class sees and hears can be stopped on every page", async () => {
  const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null, asks: false };
  const demo = { mode: "full" as const, shown: 1, targets: 2, level: 1, kbps: 12_340 };
  useStore.setState({ snapshot: snapshot({ lesson }) });
  const { rerender } = render(<OnAir />);
  expect(screen.queryByRole("status")).toBeNull();

  useStore.setState({ snapshot: snapshot({ lesson, demo, audio: true }) });
  rerender(<OnAir />);
  expect(screen.getByText("Ekraningiz ko'rsatilmoqda: 1/2 kompyuter")).toBeInTheDocument();
  expect(screen.getByText("Daraja: 1/4, 12.3 Mbit/s")).toBeInTheDocument();
  expect(screen.getByRole("meter")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "To'xtatish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("demo_stop"));
  fireEvent.click(screen.getByRole("button", { name: "Mikrofonni o'chirish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("audio_stop"));
});
