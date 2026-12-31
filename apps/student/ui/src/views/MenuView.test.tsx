import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { UiInfo } from "../api";
import { ControlView } from "./ControlView";
import { MenuView } from "./MenuView";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const info: UiInfo = {
  version: "1",
  config: null,
  tray: "normal",
  teacher: "",
  student: null,
  hand: false,
  message: null,
  notice: null,
  asked: null,
  poll: null,
  install: null,
  sending: null,
  demo: null,
  voice: false,
};
const items = () => screen.getAllByRole("menuitem").map((item) => item.textContent);

beforeEach(() => void vi.mocked(invoke).mockReset().mockResolvedValue(undefined));

test("the menu has only what can be done now", () => {
  const { rerender } = render(<MenuView info={info} />);
  expect(items()).toEqual(["Ish topshirish", "Dastur haqida"]);
  expect(invoke).toHaveBeenCalledWith("menu_fit", { height: 0 });
  rerender(<MenuView info={{ ...info, tray: "control", student: "Karimova Madina", hand: true, demo: "window" }} />);
  expect(items()).toEqual(["Qo'lni tushirish", "O'qituvchi ekrani", "Ish topshirish", "Dastur haqida", "Chiqish"]);
  expect(screen.getByText("Karimova Madina")).toBeInTheDocument();
  expect(screen.getByText(/o'qituvchi boshqaryapti/)).toBeInTheDocument();
  fireEvent.click(screen.getByText("Qo'lni tushirish"));
  expect(invoke).toHaveBeenLastCalledWith("menu_do", { item: "hand" });
});

test("the menu listens to the keyboard", () => {
  render(<MenuView info={info} />);
  const key = (name: string) => fireEvent.keyDown(window, { key: name });
  const [first, last] = screen.getAllByRole("menuitem");
  key("ArrowDown");
  expect(first).toHaveFocus();
  key("ArrowUp");
  expect(last).toHaveFocus();
  key("ArrowDown");
  expect(first).toHaveFocus();
  key("Escape");
  expect(invoke).toHaveBeenLastCalledWith("menu_do", { item: "close" });
});

test("the frame says who controls the computer and only then is seen", () => {
  render(<ControlView />);
  expect(screen.getByRole("status")).toHaveTextContent("O'qituvchi sizning kompyuteringizni boshqaryapti");
  expect(document.body.style.backgroundColor).toBe("transparent");
  expect(invoke).toHaveBeenCalledExactlyOnceWith("control_show");
});
