import type { Layer } from "@linor/proto";
import { act as settle, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { BlockedInfo, RoomSnapshot } from "../api";
import { useStore } from "../store";
import { pc, rights, snapshot } from "../testing";
import { AppsPanel } from "./AppsPanel";
import { InternetPanel } from "./InternetPanel";
import { layerTexts, type Act } from "./LessonParts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null, asks: null };
const layer = (over: Partial<Layer> = {}): Layer => ({
  mode: "inherit",
  allow: [],
  block: [],
  duration_ms: 1,
  open_categories: [],
  block_exe: [],
  only_exe: false,
  allow_exe: [],
  dev_mode: false,
  sticky: false,
  ...over,
});
const by = (over: Partial<Layer>) => ({ layer: { layer: layer(over), template_id: null } });
const blocked = (over: Partial<BlockedInfo>): BlockedInfo => ({
  ts_ms: 0,
  pc_name: "PC-01",
  host: "a.uz",
  rule: "base",
  ...over,
});

const act: Act = async (action) => {
  await action();
  return true;
};
const launchers = [{ id: "p1", name: "Python IDLE", exe: "idle.exe" }];
const web = (over: Partial<RoomSnapshot>) => <InternetPanel snapshot={snapshot({ lesson, ...over })} act={act} />;
const apps = (over: Partial<RoomSnapshot>) => (
  <AppsPanel snapshot={snapshot({ lesson, ...over })} launchers={launchers} act={act} />
);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
/** The question stands over the page. */
const answer = (name: string) => fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name }));
const box = (name: string) => screen.getByRole("checkbox", { name });
const rows = (name: string) =>
  within(screen.getByRole("list", { name })).queryAllByRole("listitem").map((x) => x.textContent);
const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });
const called = (change: object) =>
  waitFor(() => expect(invoke).toHaveBeenCalledWith("layer_set", { change }));

beforeEach(() => {
  useStore.setState({ keptSites: null });
  vi.mocked(invoke).mockReset().mockResolvedValue([]);
});

test("a ready set opens everything that the site needs", async () => {
  render(web(by({ mode: "allowlist" })));
  fireEvent.click(button("Wikipedia"));
  await called({ t: "add", list: "allow", text: "wikipedia.org wikimedia.org" });
});

test("sites are added and removed", async () => {
  render(web(by({ block: ["b.uz"] })));
  type("Sayt manzili", "a.uz/b");
  // Sections need the extension of Linor.
  expect(screen.getByText(/kengaytmasi/)).toBeVisible();
  type("Sayt manzili", "a.uz");
  fireEvent.click(button("Taqiqlash"));
  await called({ t: "add", list: "block", text: "a.uz" });
  expect(screen.queryByText(/kengaytmasi/)).toBeNull();
  await waitFor(() => expect(screen.getByLabelText("Sayt manzili")).toHaveValue(""));
  fireEvent.click(button("Ro'yxatdan olish: b.uz"));
  await called({ t: "remove", list: "block", rule: "b.uz" });
  fireEvent.click(button("Qoidalarni bekor qilish"));
  expect(invoke).not.toHaveBeenCalledWith("layer_clear");
  answer("Tozalash");
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("layer_clear"));
});

test("everything is shut, and the list comes back after it", async () => {
  const { rerender } = render(web(by({ mode: "allowlist", allow: ["a.uz", "b.uz"] })));
  expect(button("Faqat ruxsat etilganlar")).toHaveAttribute("aria-pressed", "true");
  // Where only the listed sites open, there is nothing to forbid.
  type("Sayt manzili", "c.uz");
  expect(button("Taqiqlash")).toBeDisabled();
  fireEvent.click(button("Hammasi yopiq"));
  await called({ t: "shut" });
  rerender(web(by({ mode: "allowlist" })));
  await waitFor(() => expect(button("Hammasi yopiq")).toHaveAttribute("aria-pressed", "true"));
  expect(screen.queryByLabelText("Sayt manzili")).toBeNull();
  fireEvent.click(button("Faqat ruxsat etilganlar"));
  await called({ t: "add", list: "allow", text: "a.uz b.uz" });
  fireEvent.click(button("Odatdagi qoidalar"));
  await called({ t: "mode", mode: "inherit" });
});

test("a wrong site stays in the field", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    command === "layer_set"
      ? Promise.reject(Object.assign(new Error(), { code: "bad_rule", params: {} }))
      : Promise.resolve([]),
  );
  render(web({}));
  type("Sayt manzili", "a.uz/b");
  fireEvent.click(button("Ruxsat berish"));
  expect(await screen.findByText(/sahifa manzili/)).toBeInTheDocument();
  expect(screen.getByLabelText("Sayt manzili")).toHaveValue("a.uz/b");
});

test("the policy closes the field and the mode", async () => {
  render(web({ rights: rights({ may_allow: "none", may_allowlist: false }), blocked: [blocked({})] }));
  expect(screen.getByText(/saytlarni ochish mumkin emas/)).toBeInTheDocument();
  for (const mode of ["Faqat ruxsat etilganlar", "Hammasi yopiq"]) expect(button(mode)).toBeDisabled();
  expect(screen.getByText(/rejimiga yo'l qo'ymaydi/)).toBeInTheDocument();
  expect(button("a.uz saytini butun sinfga ochish")).toBeDisabled();
  type("Sayt manzili", "b.uz");
  expect(button("Ruxsat berish")).toBeDisabled();
  expect(button("Taqiqlash")).toBeEnabled();
  await settle(async () => undefined);
});

test("parts that do not work are listed", () => {
  render(
    web({ pcs: [pc({ partial: ["mode", "allow"] }), pc({ agent_pk: "a2", pc_name: "PC-02", partial: ["mode"] })] }),
  );
  const alert = screen.getByRole("alert");
  expect(alert).toHaveTextContent('"Faqat ruxsat etilganlar" rejimi: PC-01, PC-02');
  expect(alert).toHaveTextContent("Ruxsat berilgan saytlar: PC-01");
});

test("attempts: each site once, the opened ones go, and a hard block stays", async () => {
  const list = [
    blocked({ host: "h.uz", rule: "hard_cat:games" }),
    blocked({ host: "s.uz" }),
    blocked({ host: "s.uz" }),
    blocked({ host: "www.ok.uz" }),
    blocked({ host: "x.uz" }),
    blocked({ host: "y.uz" }),
  ];
  render(web({ ...by({ allow: ["ok.uz"] }), blocked: list, pcs: [pc({ student: { id: "s", name: "Ali" } })] }));
  expect(rows("Bloklangan urinishlar")).toHaveLength(3);
  expect(rows("Bloklangan urinishlar")[0]).toMatch(/^AliPC-01h\.uz ga kirmoqchi/);
  fireEvent.click(button("Yana 1 ta urinish"));
  expect(rows("Bloklangan urinishlar")).toHaveLength(4);
  expect(screen.queryByText("www.ok.uz")).toBeNull();
  expect(screen.getByTitle("Doim yopiq toifa: O'yinlar")).toBeInTheDocument();
  expect(button("h.uz saytini butun sinfga ochish")).toBeDisabled();
  fireEvent.click(button("s.uz saytini butun sinfga ochish"));
  await called({ t: "add", list: "allow", text: "s.uz" });
});

test("the open sites, by students and by sites", async () => {
  const pcs = [
    pc({ site: "a.uz", sites: ["a.uz", "c.uz"], student: { id: "s", name: "Ali" } }),
    pc({ agent_pk: "a2", pc_name: "PC-02", site: "www.b.uz" }),
    pc({ agent_pk: "a3", pc_name: "PC-03", site: "a.uz" }),
    pc({ agent_pk: "a4", pc_name: "PC-04", active: { exe: "chrome.exe", title: "" } }),
    pc({ agent_pk: "a5", pc_name: "PC-05" }),
    pc({ agent_pk: "a6", pc_name: "PC-06", online: false, connected: false }),
  ];
  render(web({ ...by({ block: ["b.uz"] }), pcs }));
  expect(rows("Hozir ochiq saytlar")).toEqual([
    "PC-04Sayti ko'rinmaydi brauzerda Linor kengaytmasi yo'q",
    "AliPC-01a.uzYana: c.uzTaqiqlash",
    "PC-02www.b.uz yopildiRuxsat berish",
    "PC-03a.uzTaqiqlash",
  ]);
  fireEvent.click(button("Brauzeri ekranda emas: 1 o'quvchi"));
  expect(rows("brauzer ekranda emas")).toEqual(["PC-05brauzer ekranda emas"]);
  fireEvent.click(button("Saytlar bo'yicha"));
  expect(rows("Hozir ochiq saytlar")[1]).toMatch(/^a\.uz2 .*Ali, PC-03/);
  fireEvent.click(button("a.uz saytini butun sinfda taqiqlash"));
  await called({ t: "add", list: "block", text: "a.uz" });
});

test("templates are applied and deleted", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "template_list" ? [{ template_id: "t1", name: "Test" }] : []),
  );
  render(web(by({ block: ["b.uz"] })));
  fireEvent.click(await screen.findByRole("button", { name: "Qo'llash: Test", hidden: true }));
  // What was typed by hand would be lost.
  expect(invoke).not.toHaveBeenCalledWith("template_apply", expect.anything());
  answer("Qo'llash");
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("template_apply", { templateId: "t1" }));
  fireEvent.click(screen.getByRole("button", { name: "O'chirish: Test", hidden: true }));
  expect(invoke).not.toHaveBeenCalledWith("template_delete", expect.anything());
  answer("O'chirish");
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("template_delete", { templateId: "t1" }));
});

test("requests of the students", async () => {
  const request = { agent_pk: "a1", ts_ms: 0, pc_name: "PC-01", host: "a.uz", hard: null };
  const requests = [request, { ...request, host: "h.uz", hard: "hard" }];
  const { rerender } = render(web({ requests, pcs: [pc()] }));
  expect(rows("Ruxsat so'rovlari")).toEqual([
    "PC-01a.uz ruxsat so'rayaptiRad etishRuxsat berish",
    "PC-01h.uz Doim yopiq saytRad etishRuxsat berish",
  ]);
  expect(button("h.uz saytini butun sinfga ochish")).toBeDisabled();
  fireEvent.click(button("a.uz saytini butun sinfga ochish"));
  await called({ t: "add", list: "allow", text: "a.uz" });
  fireEvent.click(button("Rad etish: PC-01, h.uz"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("request_refuse", { agentPk: "a1", host: "h.uz" }));
  rerender(web({ requests, rights: rights({ may_allow: "none" }) }));
  expect(button("a.uz saytini butun sinfga ochish")).toBeDisabled();
});

test("categories are opened and closed", async () => {
  render(web({ rights: rights({ may_open_categories: ["ai", "games"] }), ...by({ open_categories: ["games"] }) }));
  const hidden = (name: string) => screen.getByRole("checkbox", { name, hidden: true });
  fireEvent.click(hidden("Sun'iy intellekt"));
  await called({ t: "category", name: "ai", open: true });
  fireEvent.click(hidden("O'yinlar"));
  await called({ t: "category", name: "games", open: false });
});

test("programs of the class, by students and by programs", async () => {
  const pcs = [
    pc({ active: { exe: "game.exe", title: "Poyga" }, behind: ["chrome.exe"], student: { id: "s", name: "Ali" } }),
    pc({ agent_pk: "a2", pc_name: "PC-02", active: { exe: "WINWORD.EXE", title: "" } }),
    pc({ agent_pk: "a3", pc_name: "PC-03", active: { exe: "game.exe", title: "" } }),
    pc({ agent_pk: "a4", pc_name: "PC-04", active: { exe: "explorer.exe", title: "" } }),
  ];
  render(apps({ programs: ["game.exe", "winword.exe"], ...by({ block_exe: ["winword.exe"] }), pcs }));
  expect(rows("Hozir ochiq")).toEqual([
    "AliPC-01gameYana: Google ChromeYopishTaqiqlash",
    "PC-02Microsoft Word yopildiRuxsat berish",
    "PC-03gameYopishTaqiqlash",
  ]);
  fireEvent.click(button("Hech narsa ochmagan: 1 o'quvchi"));
  expect(rows("ish stoli")).toEqual(["PC-04ish stoli"]);
  fireEvent.click(button("Yopish: game, PC-01"));
  expect(invoke).not.toHaveBeenCalledWith("app_close", expect.anything());
  answer("Yopish");
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("app_close", { targets: ["a1"], exe: "game.exe" }));
  fireEvent.click(button("Dasturlar bo'yicha"));
  fireEvent.click(button("game dasturini butun sinfda taqiqlash"));
  await called({ t: "exe", name: "game.exe", block: true });
  fireEvent.click(button("Yopish: game, 2 ta kompyuterda"));
  answer("Yopish");
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("app_close", { targets: ["a1", "a3"], exe: "game.exe" }));
  // By the name that people know, by the one of the policy, and by the file.
  for (const [text, name] of [["Paint", "mspaint.exe"], ["python idle", "idle.exe"], ["my.exe", "my.exe"]] as const) {
    type("Dastur nomi", text);
    fireEvent.click(button("Taqiqlash"));
    await called({ t: "exe", name, block: true });
    await waitFor(() => expect(screen.getByLabelText("Dastur nomi")).toHaveValue(""));
  }
  fireEvent.click(button("Ro'yxatdan olish: Microsoft Word"));
  await called({ t: "exe", name: "winword.exe", block: false });
  fireEvent.click(box("O'quvchi o'zi yozgan dasturni ochsin"));
  await called({ t: "dev_mode", on: true });
});

test("programs that were closed are told, and the lesson can allow its own", async () => {
  const closed = { ts_ms: new Date(2026, 0, 1, 9, 11).getTime(), pc_name: "PC-01", host: "telegram.exe", rule: "app" };
  const blocked = [closed, { ...closed, ts_ms: 0 }, { ...closed, host: "game.exe", rule: "app_base" }, { ...closed, host: "old.exe" }];
  const { unmount } = render(apps({ blocked, pcs: [pc()], ...by({ block_exe: ["telegram.exe"] }) }));
  expect(rows("Bloklangan urinishlar")).toEqual([
    "PC-01Telegram ochmoqchi bo'ldi, yopildi, 09:11Ruxsat berish",
    "PC-01game ochmoqchi bo'ldi, yopildi, 09:11Ruxsat berish",
  ]);
  expect(button("game dasturiga butun sinfda ruxsat berish")).toBeDisabled();
  fireEvent.click(button("Telegram dasturiga butun sinfda ruxsat berish"));
  await called({ t: "allow_exe", name: "telegram.exe", allow: true });
  // They are not sites.
  unmount();
  render(web({ blocked, pcs: [pc()] }));
  expect(rows("Bloklangan urinishlar")).toEqual([]);
});

test("only the listed programs run", async () => {
  const pcs = [pc({ active: { exe: "game.exe", title: "" } })];
  const { rerender } = render(apps({ pcs }));
  fireEvent.click(button("Faqat ruxsat etilganlar"));
  await called({ t: "only_exe", on: true });
  rerender(apps({ pcs, ...by({ only_exe: true, allow_exe: ["winword.exe"] }) }));
  expect(rows("Hozir ochiq")).toEqual(["PC-01game yopildiRuxsat berish"]);
  fireEvent.click(button("game dasturiga butun sinfda ruxsat berish"));
  await called({ t: "allow_exe", name: "game.exe", allow: true });
  // A program that the teacher starts is allowed first, else it would be closed at once.
  fireEvent.click(button("Python IDLE"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("app_run", { targets: "all", launcherId: "p1" }));
  const calls = vi.mocked(invoke).mock.calls;
  const at = (command: string, name: string) => calls.findIndex(([c, args]) => c === command && JSON.stringify(args).includes(name));
  expect(at("layer_set", "idle.exe")).toBeGreaterThan(-1);
  expect(at("layer_set", "idle.exe")).toBeLessThan(at("app_run", "p1"));
  expect(layerTexts(layer({ only_exe: true, allow_exe: ["a.exe"] }))).toEqual([["apps", "Faqat shu dasturlar: a.exe"]]);
});

test("the own programs of the students need a permission and a lesson", () => {
  const { rerender } = render(apps({ rights: rights({ may_dev_mode: false }) }));
  expect(box("O'quvchi o'zi yozgan dasturni ochsin")).toBeDisabled();
  expect(screen.getByText(/rejimini yoqish mumkin emas/)).toBeInTheDocument();
  rerender(apps({ lesson: null }));
  expect(box("O'quvchi o'zi yozgan dasturni ochsin")).toBeDisabled();
  expect(screen.getByLabelText("Dastur nomi")).toBeDisabled();
});

test("over the internet only templates work", async () => {
  const room = {
    pcs: [pc({ path: "net", site: "z.uz" }), pc({ agent_pk: "a2", pc_name: "PC-02" })],
    ...by({ block: ["x.uz"], block_exe: ["x.exe"] }),
    requests: [{ agent_pk: "a1", ts_ms: 0, pc_name: "PC-01", host: "y.uz", hard: null }],
  };
  const saved = layer({ mode: "allowlist", allow: ["m.uz"] });
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "template_list" ? [{ template_id: "t1", name: "Test", layer: saved }] : []),
  );
  const { rerender } = render(web(room));
  // What was typed by hand would be lost.
  fireEvent.click(await screen.findByRole("button", { name: "Yoqish: Test" }));
  answer("Yoqish");
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("template_apply", { templateId: "t1" }));
  const used = { template_id: "t1", layer: saved };
  rerender(web({ ...room, layer: used, pcs: [pc({ path: "net", partial: ["dev_mode"] })] }));
  expect(rows("Andozalar")).toEqual(["TestFaqat shu saytlar: m.uzHozir yoqilganO'chirish"]);
  expect(screen.getByText("Dasturlash rejimi: PC-01")).toBeInTheDocument();
  fireEvent.click(button("O'chirish: Test"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("layer_clear"));
  rerender(web(room));
  expect(screen.getByText(/saqlangan andozani/)).toBeInTheDocument();
  for (const name of ["y.uz saytini butun sinfga ochish", "z.uz saytini butun sinfda taqiqlash"])
    expect(button(name)).toBeDisabled();
  rerender(apps(room));
  expect(screen.getByText(/saqlangan andozani/)).toBeInTheDocument();
  expect(button("Ro'yxatdan olish: x")).toBeDisabled();
  expect(box("O'quvchi o'zi yozgan dasturni ochsin")).toBeDisabled();
  await settle(async () => undefined);
});
