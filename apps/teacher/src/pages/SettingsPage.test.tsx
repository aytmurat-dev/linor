import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { useStore } from "../store";
import { status } from "../testing";
import file from "../../../../THIRD_PARTY.md?raw";
import { parseLicenses } from "@linor/ui-kit";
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
  const field = screen.getByLabelText(/Ekran ko'rsatish chegarasi/);
  const save = screen.getByRole("button", { name: "Saqlash" });
  expect(field).toHaveValue("30");
  for (const wrong of ["0", "1001", "2.5", "x"]) {
    fireEvent.change(field, { target: { value: wrong } });
    expect(save).toBeDisabled();
  }
  fireEvent.change(field, { target: { value: text } });
  const net = screen.getByLabelText(/Internet orqali rasm/);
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
  fireEvent.click(screen.getByRole("button", { name: "Yangi ruxsatnomani yuklash" }));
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
  expect(screen.getByText(/Linor Teacher 1\.2\.3/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Dastur va litsenziyalar" }));
  const details = (await screen.findByText(/^react-dom /)).closest("details")!;
  expect(details).toHaveTextContent("MIT");
  details.open = true;
  await act(async () => void fireEvent(details, new Event("toggle")));
  expect(details).toHaveTextContent("Permission is hereby granted");
  fireEvent.click(screen.getByRole("button", { name: "Sozlamalar" }));
  expect(screen.getByRole("heading", { name: "Sozlamalar" })).toBeInTheDocument();
});

test("every part has the text of its license", () => {
  const parts = parseLicenses(file);
  expect(parts.length).toBeGreaterThan(400);
  expect(parts.filter((p) => p.license === "")).toEqual([]);
  // A text with headings of its own stays whole.
  const own = "| a | 1.0 | MIT | https://a |\n\n### a 1.0\n\n~~~~text\nOne\n\n### Terms, all\n\nTwo\n~~~~\n";
  expect(parseLicenses(own)).toEqual([{ name: "a 1.0", license: "MIT", text: "One\n\n### Terms, all\n\nTwo" }]);
});
