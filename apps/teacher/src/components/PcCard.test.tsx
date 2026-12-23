import { render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { pc } from "../testing";
import { PcCard } from "./PcCard";

test.each([
  ["offline", pc({ online: false, connected: false, user: null }), "Oflayn"],
  ["online", pc(), "Onlayn"],
  ["locked", pc({ locked: true }), "Qulflangan"],
  ["busy", pc({ busy_owner: "Karimov" }), "Band: Karimov"],
  ["error", pc({ error: "unauthorized" }), "Xato: Ruxsatnoma qabul qilinmadi."],
  ["error", pc({ connected: false, error: "offline" }), "Xato: Kompyuterga ulanib bo'lmadi."],
  ["offline", pc({ online: false, connected: false, error: "offline" }), "Oflayn"],
])("card is %s", (state, data, text) => {
  render(<PcCard pc={data} selected={false} onClick={vi.fn()} onMenu={vi.fn()} />);
  const card = screen.getByRole("button");
  expect(card).toHaveAttribute("data-state", state);
  expect(card).toHaveTextContent("PC-01");
  expect(card).toHaveTextContent(text);
});

test("a wrong clock is shown", () => {
  render(<PcCard pc={pc({ clock_bad: true })} selected={false} onClick={vi.fn()} onMenu={vi.fn()} />);
  expect(screen.getByText(/Soati noto'g'ri/)).toBeInTheDocument();
});

test("the active program is shown", () => {
  const active = { exe: "chrome.exe", title: "Dars" };
  render(<PcCard pc={pc({ active })} selected={false} onClick={vi.fn()} onMenu={vi.fn()} />);
  expect(screen.getByRole("button")).toHaveTextContent("chrome.exe Dars");
});
