import { fireEvent, render, screen } from "@testing-library/react";
import type { ComponentProps } from "react";
import { expect, test, vi } from "vitest";
import { usePictures } from "../pictures";
import { pc } from "../testing";
import { PcCard, pcNotes } from "./PcCard";

const look = { app: true, site: true, lens: false };
const show = (data: Parameters<typeof pc>[0], over: Partial<ComponentProps<typeof PcCard>> = {}) => (
  <PcCard pc={pc(data)} look={look} selected={false} onPick={vi.fn()} onOpen={vi.fn()} onHelp={vi.fn()} onSites={vi.fn()} {...over} />
);
/** The words under the picture are read with the button. */
const card = () => screen.getAllByRole("button")[0]!;

test.each([
  ["offline", { online: false, connected: false, user: null }, "o'chiq"],
  ["online", { user: null }, "hech kim kirmagan"],
  ["online", {}, "ish stoli"],
  ["online", { in_lesson: false }, "boshqarilmayapti"],
  ["online", { watches: true }, "sizni ko'ryapti"],
  ["online", { active: { exe: "chrome.exe", title: "Dars" } }, "Google Chrome"],
  ["locked", { locked: true }, "qulflangan"],
  ["busy", { busy_owner: "Karimov" }, "Band: Karimov"],
  ["busy", { busy_owner: "maintenance" }, "Windows yangilanmoqda"],
  ["error", { error: "unauthorized" }, "Ruxsatnoma qabul qilinmadi."],
  ["error", { connected: false, error: "offline" }, "Kompyuterga ulanib bo'lmadi."],
  ["offline", { online: false, connected: false, error: "offline" }, "o'chiq"],
] as const)("card is %s", (state, data, text) => {
  const { container } = render(show(data));
  expect(container.firstChild).toHaveAttribute("data-state", state);
  expect(card()).toHaveAccessibleName(`PC-01, ${text}`);
});

test("troubles: the worst is on the card, and all of them open with what to do", () => {
  const help = vi.fn();
  const open = vi.fn();
  const over = { onHelp: help, onOpen: open };
  const { rerender } = render(show({}, over));
  expect(screen.getAllByRole("button")).toHaveLength(1);
  rerender(show({ clock_bad: true }, over));
  expect(card()).toHaveAccessibleName(/soati noto'g'ri/);
  const data = { overlay: "warning" as const, disk_low: true, problems: ["lock" as const] };
  expect(pcNotes(pc(data)).map((n) => n.code)).toEqual(["lock", "memory", "disk"]);
  rerender(show(data, over));
  fireEvent.click(screen.getAllByRole("button")[1]!);
  expect(open).toHaveBeenCalledWith("notes");
  rerender(show(data, { ...over, open: "notes" }));
  fireEvent.click(screen.getByRole("button", { name: "Qayta qulflash" }));
  expect(help).toHaveBeenCalledWith("relock");
  expect(screen.getByText("Diskda joy kam")).toBeInTheDocument();
  // Without the extension it is of more use what the student does.
  rerender(show({ problems: ["extension"], user: "u", active: { exe: "mspaint.exe", title: "" } }, over));
  expect(card()).toHaveAccessibleName(/Paint/);
  expect(screen.getByRole("button", { name: "PC-01: Sayt cheklovi to'liq ishlamaydi" })).toBeInTheDocument();
  // What cannot be reached has no troubles to repair.
  expect(pcNotes(pc({ ...data, online: false }))).toEqual([]);
});

test("the open sites", () => {
  const open = vi.fn();
  const data = { site: "a.uz", sites: ["b.uz", "a.uz", "c.uz"] };
  const { rerender } = render(show(data, { onOpen: open }));
  expect(screen.getByText("a.uz")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Yana 2 ta sayt ochiq" }));
  expect(open).toHaveBeenCalledWith("sites");
  rerender(show(data, { open: "sites" }));
  expect(screen.getByText("Ochiq saytlar: 3")).toBeInTheDocument();
  expect(screen.getByText("c.uz")).toBeInTheDocument();
  // Nothing of it under a locked screen, and nothing where the sites are not wanted.
  rerender(show({ ...data, locked: true }));
  expect(screen.queryByText("a.uz")).toBeNull();
  rerender(show(data, { look: { ...look, site: false } }));
  expect(screen.queryByText("a.uz")).toBeNull();
});

test("the picture of the screen", () => {
  usePictures.setState({ a1: "blob:1" }, true);
  const { container, rerender } = render(show({}));
  const image = () => container.querySelector("img");
  expect(image()).toHaveAttribute("src", "blob:1");
  rerender(show({ online: false, connected: false }));
  expect(image()).toBeNull();
});
