import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { InstallAsk, Programs, Row, SoftState } from "../api";
import { useStore } from "../store";
import { installAsk, item, orderRow, program, softPc, softState } from "../testing";
import { failText, SoftTab } from "./SoftTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(() => Promise.resolve("C:\\tool.msi")),
  save: vi.fn(),
}));
let drop: (paths: string[]) => void = () => undefined;
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (f: (event: object) => void) => {
      drop = (paths) => f({ payload: { type: "drop", paths } });
      return Promise.resolve(() => undefined);
    },
  }),
}));
const { invoke } = await import("@tauri-apps/api/core");

let state: SoftState;
let list: Programs;
let asks: InstallAsk[];
let answers: Record<string, () => unknown>;
const onBackup = vi.fn();

beforeEach(() => {
  asks = [];
  answers = {
    soft_state: () => state,
    soft_programs: () => list,
    installs_list: () => asks,
    soft_winget: () => "1.29",
  };
  onBackup.mockReset();
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 3, classes: [], online: 0, busy: null }],
    notice: null,
    unlocking: null,
  });
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (name) => answers[name]?.());
});

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const inDialog = () => within(screen.getByRole("dialog"));
const tab = (name: string | RegExp) => fireEvent.click(screen.getByRole("tab", { name }));
const three = [softPc(1), softPc(2, { online: false }), softPc(3)];
async function show(over: Partial<SoftState> = {}, programs: Partial<Programs> = {}) {
  state = softState(over);
  list = { pcs: three, programs: [], ...programs };
  render(<SoftTab onBackup={onBackup} />);
  await screen.findByRole("heading", { name: "Dasturlarni o'rnatish" });
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("soft_programs", { refresh: false }));
  await screen.findByRole("tab", { name: "Tayyor dasturlar" });
}

test("without a recovery key nothing is installed", async () => {
  await show({ recovery: false });
  expect(screen.getByRole("heading", { name: "Avval tiklash kaliti kerak" })).toBeInTheDocument();
  expect(button("Fayl qo'shish")).toBeDisabled();
  expect(button("O'rnatish: Blender 5.0.1")).toBeDisabled();
  drop(["C:\\a.msi"]);
  expect(invoke).not.toHaveBeenCalledWith("soft_add_file", expect.anything());
  fireEvent.click(button("Tiklash kalitini yaratish"));
  expect(onBackup).toHaveBeenCalledOnce();
});

test("a deputy only looks", async () => {
  await show({ owner: false }, { programs: [program([1])] });
  expect(screen.getByText(/faqat tashkilot kaliti bor kompyuterda/)).toBeInTheDocument();
  expect(button("Internetdan izlash")).toBeDisabled();
  tab("Kompyuterlarda bor");
  expect(await screen.findByText("1 / 3")).toBeInTheDocument();
  expect(button("O'chirish: Blender")).toBeDisabled();
  expect(invoke).not.toHaveBeenCalledWith("installs_list");
});

test("the empty store tells how to begin", async () => {
  await show({ items: [] });
  expect(screen.getByRole("heading", { name: "Hali dastur qo'shilmagan" })).toBeInTheDocument();
  drop(["C:\\photo.png", "C:\\Tool.MSI"]);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("soft_add_file", { path: "C:\\Tool.MSI" }));
  expect(invoke).not.toHaveBeenCalledWith("soft_add_file", { path: "C:\\photo.png" });
});

test("a new installer goes to one computer first", async () => {
  await show({ items: [item({ tested: false, signer: null })] });
  expect(screen.getByText("Hali sinalmagan")).toBeInTheDocument();
  await waitFor(() => expect(button("Sinash: Blender 5.0.1")).toBeEnabled());
  fireEvent.click(button("Sinash: Blender 5.0.1"));
  const dialog = inDialog();
  expect(dialog.getByText("Fayl imzosiz.")).toBeInTheDocument();
  // The one that is off cannot show whether it works.
  expect(dialog.getAllByRole("radio")).toHaveLength(2);
  expect(dialog.getByRole("button", { name: "Sinash" })).toBeDisabled();
  fireEvent.click(dialog.getByRole("radio", { name: "PC-03" }));
  fireEvent.click(dialog.getByRole("button", { name: "PC-03 da sinash" }));
  const wanted = { action: "install", item_id: "i1" };
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("soft_run", { wanted, targets: ["a3"] }));
});

test("a tested program goes to those that do not have it", async () => {
  await show({ rows: [orderRow()] }, { programs: [program([1], { item_id: "i1" })] });
  expect(await screen.findByText("PC-01 da sinaldi")).toBeInTheDocument();
  await waitFor(() => expect(button("O'rnatish: Blender 5.0.1")).toBeEnabled());
  fireEvent.click(button("O'rnatish: Blender 5.0.1"));
  const dialog = inDialog();
  expect(dialog.getByRole("checkbox", { name: /PC-01/ })).not.toBeChecked();
  expect(dialog.getByRole("checkbox", { name: /PC-02 ?o'chiq/ })).toBeChecked();
  fireEvent.click(dialog.getByRole("button", { name: "Hammasi" }));
  expect(dialog.getByText("3 ta tanlandi")).toBeInTheDocument();
  fireEvent.click(dialog.getByRole("checkbox", { name: /PC-01/ }));
  fireEvent.click(dialog.getByRole("button", { name: "2 ta kompyuterga o'rnatish" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("soft_run", { wanted: { action: "install", item_id: "i1" }, targets: ["a2", "a3"] }),
  );
});

test("an unknown installer needs its parameter first", async () => {
  await show({ items: [item({ kind: "unknown", ext: "exe", args: null, tested: false })] });
  await waitFor(() => expect(button("Parametr yozish: Blender 5.0.1")).toBeEnabled());
  fireEvent.click(button("Parametr yozish: Blender 5.0.1"));
  const dialog = inDialog();
  expect(dialog.getByRole("button", { name: "Saqlash" })).toBeDisabled();
  fireEvent.change(dialog.getByLabelText("Parametr"), { target: { value: " /quiet " } });
  // Also with the keyboard.
  fireEvent.submit(dialog.getByLabelText("Parametr").closest("form")!);
  const args = { itemId: "i1", name: "Blender", version: "5.0.1", args: "/quiet" };
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("soft_set_item", args));
});

test("a program is found on the internet", async () => {
  await show({ items: [] });
  answers["soft_search"] = () => [{ name: "VLC media player", winget_id: "VideoLAN.VLC", version: "3.0.23" }];
  fireEvent.click(screen.getAllByRole("button", { name: "Internetdan izlash" })[0]!);
  const dialog = inDialog();
  fireEvent.change(dialog.getByLabelText("Dastur nomi"), { target: { value: "vlc" } });
  fireEvent.click(dialog.getByRole("button", { name: "Izlash" }));
  fireEvent.click(await dialog.findByRole("button", { name: "Qo'shish: VLC media player" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("soft_fetch", { wingetId: "VideoLAN.VLC", name: "VLC media player" }),
  );
});

test.each([
  ["soft_no_winget", "Bu kompyuterda winget yo'q"],
  ["soft_winget", /internetga ulanganini tekshiring/],
])("a search that fails with %s", async (code, text) => {
  await show();
  answers["soft_search"] = () => {
    throw Object.assign(new Error(), { code, params: {} });
  };
  fireEvent.click(button("Internetdan izlash"));
  fireEvent.change(inDialog().getByLabelText("Dastur nomi"), { target: { value: "vlc" } });
  fireEvent.click(inDialog().getByRole("button", { name: "Izlash" }));
  expect(await inDialog().findByText(text)).toBeInTheDocument();
});

test("a download that fails says why and is tried again", async () => {
  await show({ fetches: [{ winget_id: "Spotify.Spotify", name: "Spotify", code: "soft_user_only" }] });
  expect(screen.getByText(/faqat bitta foydalanuvchi uchun/)).toBeInTheDocument();
  fireEvent.click(button("Qayta urinish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("soft_fetch", { wingetId: "Spotify.Spotify", name: "Spotify" }));
});

test("old programs are found and updated", async () => {
  const on = program([1, 3]).on.map((pc) => ({ ...pc, version: "4.0", old: pc.agent_pk === "a1" }));
  await show({}, {
    programs: [
      program([], { on, latest: "5.0.1", item_id: "i1" }),
      program([1, 2, 3], { name: "Chrome", publisher: "Google LLC", protected: true }),
    ],
  });
  tab("Kompyuterlarda bor");
  expect(await screen.findByText("1 tasida eski")).toBeInTheDocument();
  expect(screen.getByText("Linor uchun kerak")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "O'chirish: Chrome" })).toBeNull();
  fireEvent.change(screen.getByLabelText("Ko'rsatish"), { target: { value: "old" } });
  expect(screen.queryByText("Chrome")).toBeNull();
  fireEvent.click(button("Yangilash: Blender"));
  fireEvent.click(inDialog().getByRole("button", { name: "1 ta kompyuterga o'rnatish" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("soft_run", { wanted: { action: "install", item_id: "i1" }, targets: ["a1"] }),
  );
});

test("a program is removed only after a question", async () => {
  await show({}, { programs: [program([1, 3])] });
  tab("Kompyuterlarda bor");
  fireEvent.click(await screen.findByRole("button", { name: "O'chirish: Blender" }));
  expect(invoke).not.toHaveBeenCalledWith("soft_run", expect.anything());
  expect(inDialog().getByText(/sozlamalari ham yo'qolishi mumkin/)).toBeInTheDocument();
  fireEvent.click(inDialog().getByRole("button", { name: "2 ta kompyuterdan o'chirish" }));
  const wanted = { action: "remove", name: "Blender", publisher: "Blender Foundation", args: undefined };
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("soft_run", { wanted, targets: ["a1", "a3"] }));
});

test("what cannot be removed from here", async () => {
  const manual = program([1]).on.map((pc) => ({ ...pc, removal: "manual" as const }));
  const own = program([1]).on.map((pc) => ({ ...pc, scope: "user" as const }));
  await show({}, { programs: [program([], { on: manual }), program([], { name: "Zoom", on: own })] });
  tab("Kompyuterlarda bor");
  expect(await screen.findByText("Kompyuterning o'zida o'chiriladi")).toBeInTheDocument();
  expect(screen.getByText("Faqat bitta foydalanuvchida")).toBeInTheDocument();
  fireEvent.click(button("Parametr yozish: Blender"));
  fireEvent.change(inDialog().getByLabelText("Parametr"), { target: { value: "/S" } });
  fireEvent.click(inDialog().getByRole("button", { name: "Davom etish" }));
  fireEvent.click(inDialog().getByRole("button", { name: "1 ta kompyuterdan o'chirish" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("soft_run", { wanted: expect.objectContaining({ args: "/S" }) as object, targets: ["a1"] }),
  );
});

test("an order is shown computer by computer", async () => {
  const rows: Row[] = [
    orderRow(),
    orderRow({ agent_pk: "a2", state: "waiting" }),
    orderRow({ agent_pk: "a3", state: "failed", code: "exit", exit: 1603 }),
    orderRow({ order_id: "o0", item_id: null, action: "remove", name: "Tool", version: "" }),
  ];
  await show({ rows });
  tab("Topshiriqlar: 1/3");
  expect(screen.getByRole("heading", { name: "Blender 5.0.1: 1 / 3" })).toBeInTheDocument();
  expect(screen.getByText("O'chiq, yonganda o'rnatiladi")).toBeInTheDocument();
  expect(screen.getByText("Xato 1603: o'rnatuvchi to'xtadi")).toBeInTheDocument();
  expect(screen.getByText("1 / 1 tayyor")).toBeInTheDocument();
  fireEvent.click(button("Xatolarini takrorlash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("soft_run", { wanted: { action: "install", item_id: "i1" }, targets: ["a3"] }),
  );
  await waitFor(() => expect(button("Qolganini bekor qilish")).toBeEnabled());
  fireEvent.click(button("Qolganini bekor qilish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("soft_cancel", { orderId: "o1", agentPk: null }));
});

test.each(["no_change", "still_there", "timeout", "interrupted", "manual", "protected", "missing", "file", "start", "key", "lost"])(
  "the failure %s has words",
  (code) => expect(failText({ code, exit: null })).not.toMatch(/soft\.|fail_|kutilmagan/i),
);

test("a student is allowed, gets a code or a refusal", async () => {
  asks = [installAsk(), installAsk({ request_id: "q2", pc_name: "PC-12", file: "mod.exe", kind: "unknown", args: null, signer: null })];
  await show();
  const [first, second] = (await screen.findAllByRole("button", { name: "Ruxsat berish" })) as [HTMLElement, HTMLElement];
  expect(second).toBeDisabled();
  expect(screen.getAllByRole("button", { name: "Kod olish" })[1]).toBeDisabled();
  expect(screen.getByText("Imzosiz")).toBeInTheDocument();
  const asked = { agent_pk: "a1", request_id: "q1", sha256: "ab", file: "Scratch.exe" };
  answers["installs_answer"] = () => null;
  fireEvent.click(first);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("installs_answer", { asked, answer: { do: "allow", args: "/S" } }));

  // The parameter is written for one request.
  fireEvent.click(button("Parametr yozish"));
  fireEvent.change(inDialog().getByLabelText("Parametr"), { target: { value: "/quiet" } });
  fireEvent.click(inDialog().getByRole("button", { name: "Saqlash" }));
  answers["installs_answer"] = () => ({ code: "K7PM-3XRD", until_ms: Date.now() + 581_000 });
  await waitFor(() => expect(screen.getAllByRole("button", { name: "Kod olish" })[1]).toBeEnabled());
  fireEvent.click(screen.getAllByRole("button", { name: "Kod olish" })[1]!);
  expect(await screen.findByText("K7PM-3XRD")).toBeInTheDocument();
  expect(inDialog().getByRole("timer")).toHaveTextContent(/09:4/);
  expect(invoke).toHaveBeenCalledWith("installs_answer", {
    asked: { ...asked, request_id: "q2", file: "mod.exe" },
    answer: { do: "code", args: "/quiet" },
  });
  fireEvent.click(inDialog().getByRole("button", { name: "Yopish" }));

  answers["installs_answer"] = () => null;
  await waitFor(() => expect(screen.getAllByRole("button", { name: "Rad etish" })[0]).toBeEnabled());
  fireEvent.click(screen.getAllByRole("button", { name: "Rad etish" })[0]!);
  fireEvent.change(inDialog().getByLabelText("Sababi"), { target: { value: "bu o'yin" } });
  fireEvent.click(inDialog().getByRole("button", { name: "Rad etish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("installs_answer", { asked, answer: { do: "refuse", reason: "bu o'yin" } }));
});

test("a code that was given out is shown again until its time is over", async () => {
  asks = [installAsk({ code: { code: "K7PM-3XRD", until_ms: Date.now() - 1 } })];
  await show();
  fireEvent.click(await screen.findByRole("button", { name: "Kodni ko'rish" }));
  expect(inDialog().getByRole("timer")).toHaveTextContent("Vaqti o'tdi");
});
