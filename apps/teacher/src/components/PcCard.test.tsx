import { render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { usePictures } from "../pictures";
import { pc } from "../testing";
import { PcCard, pcNotes } from "./PcCard";

test.each([
  ["offline", pc({ online: false, connected: false, user: null }), "O'chiq"],
  ["online", pc({ user: null }), "Hech kim kirmagan"],
  ["locked", pc({ locked: true }), "Qulflangan"],
  ["busy", pc({ busy_owner: "Karimov" }), "Band: Karimov"],
  ["busy", pc({ busy_owner: "maintenance" }), "Windows yangilanmoqda"],
  ["error", pc({ error: "unauthorized" }), "Xato: Ruxsatnoma qabul qilinmadi."],
  ["error", pc({ connected: false, error: "offline" }), "Xato: Kompyuterga ulanib bo'lmadi."],
  ["offline", pc({ online: false, connected: false, error: "offline" }), "O'chiq"],
])("card is %s", (state, data, text) => {
  render(<PcCard pc={data} selected={false} onClick={vi.fn()} />);
  const card = screen.getByRole("button");
  expect(card).toHaveAttribute("data-state", state);
  expect(card).toHaveTextContent("PC-01");
  expect(card).toHaveTextContent(text);
});

test("a wrong clock is shown", () => {
  render(<PcCard pc={pc({ clock_bad: true })} selected={false} onClick={vi.fn()} />);
  expect(screen.getByText(/Soati noto'g'ri/)).toBeInTheDocument();
});

test("the active program is shown", () => {
  const active = { exe: "chrome.exe", title: "Dars" };
  render(<PcCard pc={pc({ active })} selected={false} onClick={vi.fn()} />);
  expect(screen.getByRole("button")).toHaveTextContent(/chrome\.exe.*Dars/);
});

test("the worst trouble is on the card, the rest is in the panel", () => {
  const show = (data: Parameters<typeof pc>[0]) => (
    <PcCard pc={pc(data)} selected={false} onClick={vi.fn()} />
  );
  const { rerender } = render(show({}));
  const card = screen.getByRole("button");
  expect(card).not.toHaveTextContent(/Muzlatilgan|xotira|Diskda/);
  rerender(show({ locked: true, problems: ["lock"] }));
  expect(card).toHaveTextContent("Qulf ekrani ko'rinmayapti");
  rerender(show({ frozen: true, overlay: "warning", disk_low: true }));
  expect(card).toHaveTextContent("Vaqtinchalik xotira to'lib bormoqda");
  expect(pcNotes(pc({ frozen: true, overlay: "warning", disk_low: true })).map((n) => n.text)).toEqual([
    "Vaqtinchalik xotira to'lib bormoqda",
    "Diskda joy kam",
    "Muzlatilgan",
  ]);
  rerender(show({ frozen: true, overlay: "critical" }));
  expect(card).toHaveTextContent("Vaqtinchalik xotira to'ldi");
});

test("the picture of the screen", () => {
  usePictures.setState({ a1: "blob:1" }, true);
  const show = (data: Parameters<typeof pc>[0], picture = true) => (
    <PcCard pc={pc(data)} selected={false} picture={picture} onClick={vi.fn()} />
  );
  const { container, rerender } = render(show({}));
  const image = () => container.querySelector("img");
  expect(image()).toHaveAttribute("src", "blob:1");
  expect(image()).not.toHaveClass("opacity-35");
  expect(container.querySelector("svg")).toBeNull();
  rerender(show({ picture_old: true, locked: true }));
  expect(image()).toHaveClass("opacity-35");
  expect(container.querySelector("svg")).not.toBeNull();
  rerender(show({}, false));
  expect(image()).toBeNull();
});
