import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { agent } from "../testing";
import { PcsTab } from "./PcsTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

test.each([
  [true, null],
  [false, /unga ulanib bo'lmadi/],
])("removing a computer tells when it was not reached (%s)", async (unpaired, warning) => {
  const own = agent({ state: "active", pc_name: "PC-01" });
  const answers: Record<string, unknown> = {
    agent_list: [own],
    agent_remove: unpaired,
    scan_ranges_get: [],
  };
  vi.mocked(invoke).mockImplementation((name) => Promise.resolve(answers[name]));
  const refresh = () => Promise.resolve();
  const rooms = [{ room_id: own.room_id, name: "Xona", active: 1, classes: [], online: 0, busy: null }];
  useStore.setState({ rooms, notice: null, refresh });
  await act(async () => void render(<PcsTab />));
  fireEvent.click(screen.getByRole("button", { name: "Ro'yxatdan olib tashlash" }));
  const buttons = screen.getAllByRole("button", { name: "Ro'yxatdan olib tashlash" });
  await act(async () => void fireEvent.click(buttons[buttons.length - 1]!));
  expect(invoke).toHaveBeenCalledWith("agent_remove", { agentPk: own.agent_pk });
  const { notice } = useStore.getState();
  if (warning === null) expect(notice).toBeNull();
  else expect(notice?.text).toMatch(warning);
});
