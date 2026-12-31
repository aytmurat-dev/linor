import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { Install } from "../api";
import { InstallView } from "./InstallView";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
beforeEach(() => void vi.mocked(invoke).mockReset().mockResolvedValue(undefined));

const button = (name: string) => screen.getByRole("button", { name });
const state = (over: Partial<Install>): Install => ({
  step: "waiting",
  file: "Scratch.exe",
  size: 3 << 20,
  left_s: 0,
  tries: 0,
  text: "",
  exit: null,
  ends_ms: Date.now() + 700_000,
  ...over,
});

test("a file is chosen, and a refusal is explained", async () => {
  vi.mocked(invoke).mockRejectedValue("pause 40");
  const { rerender } = render(<InstallView install={null} sending={null} />);
  fireEvent.click(button("Fayl tanlash"));
  expect(await screen.findByRole("alert")).toHaveTextContent("40 soniyadan keyin");
  expect(invoke).toHaveBeenCalledExactlyOnceWith("install_ask");
  rerender(<InstallView install={null} sending="Scratch.exe" />);
  expect(screen.getByText("Scratch.exe")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Fayl tanlash" })).toBeNull();
});

test("the student waits, or takes the request back", () => {
  render(<InstallView install={state({})} sending={null} />);
  expect(screen.getByText(/Yana 12 daqiqa kutadi/)).toBeInTheDocument();
  expect(screen.getByText("3 MB")).toBeInTheDocument();
  fireEvent.click(button("Bekor qilish"));
  expect(invoke).toHaveBeenCalledExactlyOnceWith("install_cancel");
});

test("a code is typed in any form", async () => {
  vi.mocked(invoke).mockRejectedValue("wrong_code 3");
  const { rerender } = render(<InstallView install={state({})} sending={null} />);
  fireEvent.click(button("Kodim bor"));
  fireEvent.click(button("Orqaga"));
  rerender(<InstallView install={state({ step: "code", tries: 5 })} sending={null} />);
  const field = await screen.findByLabelText("Administrator bergan kod");
  expect(button("O'rnatish")).toBeDisabled();
  fireEvent.change(field, { target: { value: "k7pm 3xrq" } });
  expect(field).toHaveValue("K7PM-3XRQ");
  fireEvent.click(button("O'rnatish"));
  expect(await screen.findByRole("alert")).toHaveTextContent("Yana 3 marta");
  expect(invoke).toHaveBeenCalledExactlyOnceWith("install_code", { code: "K7PM-3XRQ" });
  await waitFor(() => expect(button("O'rnatish")).toBeEnabled());
});

test.each<[Partial<Install>, string, string]>([
  [{ step: "installing" }, "O'rnatilmoqda", "Kompyuterni o'chirmang"],
  [{ step: "done", text: "Scratch" }, "Scratch o'rnatildi", "Windows menyusidan"],
  [{ step: "reboot", text: "Scratch" }, "Scratch o'rnatildi", "qayta yoqilgandan keyin"],
  [{ step: "failed", text: "exit", exit: 1603 }, "O'rnatib bo'lmadi", "1603"],
  [{ step: "failed", text: "timeout" }, "O'rnatib bo'lmadi", "juda uzoq"],
  [{ step: "refused", text: "bu o'yin", left_s: 60 }, "Ruxsat berilmadi", "Administrator: bu o'yin"],
  [{ step: "expired" }, "Javob kelmadi", "qayta so'rang"],
  [{ step: "tries", left_s: 60 }, "Kod ko'p marta noto'g'ri yozildi", "1 daqiqadan keyin"],
])("state %o", (over, title, text) => {
  render(<InstallView install={state(over)} sending={null} />);
  expect(screen.getByRole("heading", { name: title })).toBeInTheDocument();
  expect(screen.getByText(new RegExp(text))).toBeInTheDocument();
  fireEvent.click(button("Yopish"));
  expect(invoke).toHaveBeenCalledExactlyOnceWith("install_close");
});
