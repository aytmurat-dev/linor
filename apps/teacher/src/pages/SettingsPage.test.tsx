import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { useStore } from "../store";
import { status } from "../testing";
import { SettingsPage } from "./SettingsPage";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve([])) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn(() => Promise.resolve("C:\\a.lnrpermit")), save: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  useStore.setState({ status: status() });
});

test.each([["25", 25], ["", null]])("speed limit %j", (text, demoMbps) => {
  useStore.setState({ settings: { lang: "ru", my_name: "Ustoz", demo_mbps: 30, net_mbps: 4 } });
  render(<SettingsPage />);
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

test("a teacher with a permit loads the next one", async () => {
  useStore.setState({
    status: status({ access: "none" }),
    refresh: () => Promise.resolve(),
    settings: { lang: "ru", my_name: "Ustoz", demo_mbps: null, net_mbps: null },
  });
  render(<SettingsPage />);
  expect(screen.getByLabelText("Ismingiz")).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Ruxsatnomani yangilash" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("permit_renew", { path: "C:\\a.lnrpermit" }));
});

test("the diagnostics go to the chosen file", async () => {
  const { save } = await import("@tauri-apps/plugin-dialog");
  render(<SettingsPage />);
  const button = screen.getByRole("button", { name: "Diagnostika faylini saqlash" });
  vi.mocked(save).mockResolvedValueOnce(null);
  fireEvent.click(button);
  await waitFor(() => expect(save).toHaveBeenCalledTimes(1));
  expect(invoke).not.toHaveBeenCalled();
  vi.mocked(save).mockResolvedValueOnce("C:\\d.zip");
  fireEvent.click(button);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("diag_save", { path: "C:\\d.zip" }));
});

test("the version and the list of licenses", async () => {
  useStore.setState({ status: status({ version: "1.2.3" }) });
  render(<SettingsPage />);
  expect(screen.getByText("Linor Teacher. Versiya 1.2.3")).toBeInTheDocument();
  const details = screen.getByText(/litsenziyalari/).closest("details")!;
  details.open = true;
  await act(async () => void fireEvent(details, new Event("toggle")));
  expect(await screen.findByText(/react-dom/)).toBeInTheDocument();
});
