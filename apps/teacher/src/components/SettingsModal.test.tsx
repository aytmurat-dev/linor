import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { useStore } from "../store";
import { SettingsModal } from "./SettingsModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve([])) }));
const { invoke } = await import("@tauri-apps/api/core");

beforeEach(() => vi.mocked(invoke).mockClear());

test.each([["25", 25], ["", null]])("speed limit %j", (text, demoMbps) => {
  useStore.setState({ settings: { lang: "ru", my_name: "Ustoz", demo_mbps: 30, net_mbps: 4 } });
  render(<SettingsModal onClose={vi.fn()} />);
  const field = screen.getByLabelText(/Namoyish tezligi/);
  const save = screen.getByRole("button", { name: "Saqlash" });
  expect(field).toHaveValue("30");
  for (const wrong of ["0", "1001", "2.5", "x"]) {
    fireEvent.change(field, { target: { value: wrong } });
    expect(save).toBeDisabled();
  }
  fireEvent.change(field, { target: { value: text } });
  const net = screen.getByLabelText(/Internet tezligi/);
  fireEvent.change(net, { target: { value: "0" } });
  expect(save).toBeDisabled();
  fireEvent.change(net, { target: { value: "6" } });
  fireEvent.click(save);
  expect(invoke).toHaveBeenCalledWith("settings_set", {
    lang: "ru",
    myName: "Ustoz",
    demoMbps,
    netMbps: 6,
  });
});
