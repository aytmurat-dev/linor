import { render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { pc } from "../testing";
import { PcPanel } from "./PcPanel";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

beforeEach(() =>
  vi.mocked(invoke).mockReset().mockResolvedValue({
    active: { exe: "chrome.exe", title: "Dars", since_ms: 0 },
    hosts: [
      { ts_ms: 2, host: "a.uz", action: "block" },
      { ts_ms: 1, host: "b.uz", action: "allow" },
    ],
  }),
);

test("the program and the last hosts are shown", async () => {
  render(<PcPanel pc={pc()} onClose={vi.fn()} />);
  expect(await screen.findByText("chrome.exe")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("guard_now", { agentPk: "a1" });
  expect(screen.getAllByRole("listitem")).toHaveLength(2);
  expect(screen.getAllByText("bloklangan")).toHaveLength(1);
});

test("a computer without a connection is not asked", () => {
  render(<PcPanel pc={pc({ connected: false })} onClose={vi.fn()} />);
  expect(screen.getByText("Kompyuter ulanmagan.")).toBeInTheDocument();
  expect(invoke).not.toHaveBeenCalled();
});
