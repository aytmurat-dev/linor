import type { Layer } from "@linor/proto";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { ActionResult, BlockedInfo, RoomSnapshot } from "../api";
import { pc, rights, snapshot } from "../testing";
import { InternetPanel } from "./InternetPanel";
import { Programs } from "./LessonParts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null, asks: false };
const layer = (over: Partial<Layer> = {}): Layer => ({
  mode: "inherit",
  allow: [],
  block: [],
  duration_ms: 1,
  open_categories: [],
  block_exe: [],
  dev_mode: false,
  sticky: false,
  ...over,
});
const blocked = (over: Partial<BlockedInfo>): BlockedInfo => ({
  ts_ms: 0,
  pc_name: "PC-01",
  host: "a.uz",
  rule: "base",
  ...over,
});

const act = async (action: () => Promise<ActionResult[]>) => void (await action());
const Panels = ({ snapshot }: { snapshot: RoomSnapshot }) => (
  <>
    <InternetPanel snapshot={snapshot} act={act} />
    <Programs snapshot={snapshot} act={act} />
  </>
);
const show = (over: Partial<RoomSnapshot>) =>
  render(<Panels snapshot={snapshot({ lesson, ...over })} />);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const box = (name: string) => screen.getByRole("checkbox", { name });
const called = (change: object) =>
  waitFor(() => expect(invoke).toHaveBeenCalledWith("layer_set", { change }));

beforeEach(() => vi.mocked(invoke).mockReset().mockResolvedValue([]));

test("a ready set opens everything that the site needs", async () => {
  show({ layer: { layer: layer({ mode: "allowlist" }), template_id: null } });
  fireEvent.click(button("+ Wikipedia"));
  await called({ t: "add", list: "allow", text: "wikipedia.org wikimedia.org" });
});

test("sites are added and removed", async () => {
  show({ layer: { layer: layer({ block: ["b.uz"] }), template_id: null } });
  fireEvent.change(screen.getByLabelText("Saytni bloklash"), { target: { value: "a.uz/b" } });
  // Sections need the extension of Linor.
  expect(screen.getByText(/kengaytmasi/)).toBeVisible();
  fireEvent.change(screen.getByLabelText("Saytni bloklash"), { target: { value: "a.uz" } });
  fireEvent.click(button("Bloklash"));
  await called({ t: "add", list: "block", text: "a.uz" });
  expect(screen.queryByText(/kengaytmasi/)).toBeNull();
  await waitFor(() => expect(screen.getByLabelText("Saytni bloklash")).toHaveValue(""));
  fireEvent.click(button("Ro'yxatdan olish: b.uz"));
  await called({ t: "remove", list: "block", rule: "b.uz" });
  fireEvent.click(button("Faqat shu saytlar"));
  await called({ t: "mode", mode: "allowlist" });
  fireEvent.click(button("Tozalash"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("layer_clear"));
});

test("a wrong site stays in the field", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    command === "layer_set"
      ? Promise.reject(Object.assign(new Error(), { code: "bad_rule", params: {} }))
      : Promise.resolve([]),
  );
  show({});
  const field = screen.getByLabelText("Saytga ruxsat berish");
  fireEvent.change(field, { target: { value: "a.uz/b" } });
  fireEvent.click(button("Ruxsat berish"));
  expect(await screen.findByText(/sahifa manzili/)).toBeInTheDocument();
  expect(field).toHaveValue("a.uz/b");
});

test("the policy closes the field and the mode", () => {
  show({
    rights: rights({ may_allow: "none", may_allowlist: false }),
    blocked: [blocked({})],
  });
  expect(screen.getByLabelText("Saytga ruxsat berish")).toBeDisabled();
  expect(screen.getByText(/saytlarni ochish mumkin emas/)).toBeInTheDocument();
  expect(button("Faqat shu saytlar")).toBeDisabled();
  expect(screen.getByText(/rejimi mumkin emas/)).toBeInTheDocument();
  expect(button("Ruxsat berish: a.uz")).toBeDisabled();
  expect(screen.getByLabelText("Saytni bloklash")).toBeEnabled();
});

test("parts that do not work are listed", () => {
  show({
    pcs: [pc({ partial: ["mode", "allow"] }), pc({ agent_pk: "a2", pc_name: "PC-02", partial: ["mode"] })],
  });
  const alert = screen.getByRole("alert");
  expect(alert).toHaveTextContent('"Faqat shu saytlar" rejimi: PC-01, PC-02');
  expect(alert).toHaveTextContent("Ruxsat berilgan saytlar: PC-01");
});

test("refused hosts can be allowed unless the block is hard", async () => {
  show({
    blocked: [blocked({ host: "h.uz", rule: "hard_cat:games" }), blocked({ host: "s.uz" })],
  });
  expect(screen.getByText("Qat'iy bloklangan kategoriya: games")).toBeInTheDocument();
  expect(button("Ruxsat berish: h.uz")).toBeDisabled();
  fireEvent.click(button("Ruxsat berish: s.uz"));
  await called({ t: "add", list: "allow", text: "s.uz" });
});

test("templates are applied and deleted", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "template_list" ? [{ template_id: "t1", name: "Test" }] : []),
  );
  show({ layer: { layer: layer({ block: ["b.uz"] }), template_id: null } });
  fireEvent.click(await screen.findByRole("button", { name: "Qo'llash: Test" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("template_apply", { templateId: "t1" }));
  fireEvent.click(button("O'chirish: Test"));
  expect(invoke).not.toHaveBeenCalledWith("template_delete", expect.anything());
  fireEvent.click(button("O'chirish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("template_delete", { templateId: "t1" }));
});

test("requests of the students", async () => {
  const request = { agent_pk: "a1", ts_ms: 0, pc_name: "PC-01", host: "a.uz", hard: null };
  const requests = [request, { ...request, host: "h.uz", hard: "hard" }];
  const { rerender } = show({ requests });
  const list = within(screen.getByRole("region", { name: "Ruxsat so'rovlari" }));
  expect(list.getByRole("heading")).toHaveTextContent("Ruxsat so'rovlari (2)");
  expect(list.getByText("Qat'iy bloklangan sayt")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Ruxsat berish: PC-01, h.uz" })).toBeNull();
  fireEvent.click(button("Ruxsat berish: PC-01, a.uz"));
  await called({ t: "add", list: "allow", text: "a.uz" });

  const closed = snapshot({ lesson, requests, rights: rights({ may_allow: "none" }) });
  rerender(<Panels snapshot={closed} />);
  expect(screen.queryByRole("button", { name: "Ruxsat berish: PC-01, a.uz" })).toBeNull();
  expect(list.getByText(/saytlarni ochish mumkin emas/)).toBeInTheDocument();
  rerender(<Panels snapshot={snapshot({ lesson })} />);
  expect(screen.queryByRole("region", { name: "Ruxsat so'rovlari" })).toBeNull();
});

test("categories are opened and closed", async () => {
  show({
    rights: rights({ may_open_categories: ["ai", "games"] }),
    layer: { layer: layer({ open_categories: ["games"] }), template_id: null },
  });
  fireEvent.click(box("ai"));
  await called({ t: "category", name: "ai", open: true });
  fireEvent.click(box("games"));
  await called({ t: "category", name: "games", open: false });
});

test("programs of the lesson", async () => {
  show({
    programs: ["chrome.exe", "game.exe", "word.exe"],
    layer: { layer: layer({ block_exe: ["word.exe"] }), template_id: null },
  });
  const choice = screen.getByRole("combobox", { name: "Dastur" });
  expect(within(choice).getAllByRole("option").map((o) => o.textContent)).toEqual(["chrome.exe", "game.exe"]);
  fireEvent.change(choice, { target: { value: "game.exe" } });
  fireEvent.click(button("Dasturni bloklash"));
  await called({ t: "exe", name: "game.exe", block: true });
  fireEvent.click(button("Ro'yxatdan olish: word.exe"));
  await called({ t: "exe", name: "word.exe", block: false });
  expect(screen.getByText(/saqlanadigan papkadagi istalgan dastur ishlaydi/)).toBeInTheDocument();
  fireEvent.click(box("Dasturlash rejimi"));
  await called({ t: "dev_mode", on: true });
});

test("the programming mode needs a permission and a lesson", () => {
  const { rerender } = show({ rights: rights({ may_dev_mode: false }), programs: ["a.exe"] });
  expect(box("Dasturlash rejimi")).toBeDisabled();
  expect(screen.getByText(/rejimini yoqish mumkin emas/)).toBeInTheDocument();
  rerender(<Panels snapshot={snapshot({ programs: ["a.exe"] })} />);
  expect(box("Dasturlash rejimi")).toBeDisabled();
  expect(button("Dasturni bloklash")).toBeDisabled();
});

test("over the internet only templates work", async () => {
  show({
    pcs: [pc({ path: "net" }), pc({ agent_pk: "a2", pc_name: "PC-02" })],
    layer: { layer: layer({ block: ["x.uz"] }), template_id: null },
    rights: rights({ may_open_categories: ["games"] }),
    programs: ["a.exe"],
    requests: [{ agent_pk: "a1", ts_ms: 0, pc_name: "PC-01", host: "y.uz", hard: null }],
  });
  expect(screen.getAllByText(/faqat saqlangan andozalarni/)).toHaveLength(2);
  for (const name of ["Ro'yxatdan olish: x.uz", "Dasturni bloklash"]) expect(button(name)).toBeDisabled();
  for (const name of ["games", "Dasturlash rejimi"]) expect(box(name)).toBeDisabled();
  expect(screen.queryByRole("button", { name: /y\.uz/ })).toBeNull();
});
