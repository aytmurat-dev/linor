import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, test, vi } from "vitest";
import type { LessonInfo, RoomSnapshot, Seating } from "../api";
import { useStore, type Page } from "../store";
import { pc, snapshot, status } from "../testing";
import { Band } from "../components/Band";
import { Topbar } from "../components/Topbar";
import { RoomPage } from "./RoomPage";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => undefined) }),
}));
const { invoke } = await import("@tauri-apps/api/core");

const mine: LessonInfo = { lesson_id: "l", mine: true, owner_name: null, started_ms: Date.now(), class: null, asks: null };

/** The page with what stands over every page. */
const Room = () => (
  <>
    <Topbar />
    <Band />
    <RoomPage roomId="r1" />
  </>
);

function show(lesson: LessonInfo | null) {
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [], online: 0, busy: null }],
    snapshot: snapshot({
      lesson,
      pcs: [pc(), pc({ agent_pk: "a2", pc_name: "PC-02", online: false, connected: false, in_lesson: false })],
    }),
  });
  render(<Room />);
}
const inDialog = (name: string) => within(screen.getByRole("dialog")).getByRole("button", { name });
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const patch = (over: Partial<RoomSnapshot>) =>
  act(() => useStore.setState((s) => ({ snapshot: { ...s.snapshot!, ...over } })));
/** A command of the panel at the left. */
const tool = (name: string) =>
  within(screen.getByRole("toolbar", { name: "Tanlanganlar uchun amallar" })).getByRole("button", { name });

beforeEach(() => {
  useStore.setState({
    page: "room",
    selectedRoom: "r1",
    selection: [],
    lockText: null,
    notice: null,
    look: { fit: true, zoom: 180, sort: "seat", app: true, site: true, lens: false },
  });
  vi.mocked(invoke).mockReset().mockImplementation(() => Promise.resolve([]));
});

test("tools need a lesson, then a computer", async () => {
  show(null);
  expect(tool("Qulflash")).toBeDisabled();
  expect(tool("Qulflash")).toHaveAccessibleDescription("Siz xonada emassiz.");
  expect(button("Xonaga kirish")).toBeEnabled();
  patch({ lesson: mine });
  expect(tool("Qulflash")).toHaveAccessibleDescription("Avval kompyuterni tanlang");
  // The one that is off takes nothing.
  fireEvent.click(button(/^PC-02/));
  expect(tool("Qulflash")).toHaveAccessibleDescription("Bu kompyuter o'chiq");
  patch({ pcs: [pc(), pc({ agent_pk: "a2", pc_name: "PC-02" })] });
  expect(tool("Qulflash")).toBeEnabled();
  fireEvent.click(button(/^PC-01/));
  expect(tool("Qulflash")).toBeEnabled();
  expect(tool("Boshqarish")).toHaveAccessibleDescription("Bitta kompyuterni tanlang");
  await act(async () => undefined);
});

test("a busy room cannot be taken", () => {
  show({ lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: null });
  expect(screen.getByText(/Karimov/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Xonaga kirish" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Majburiy egallash" })).toBeNull();
});

test("a lesson begins without the computers of another teacher", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? { students: [], seats: {}, last_class: null, by_seats: false } : []),
  );
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [], online: 0, busy: null }],
    snapshot: snapshot({
      lesson: { lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: null },
      pcs: [pc({ pc_name: "PC-07", busy_owner: "Karimov" }), pc({ agent_pk: "a2" })],
    }),
  });
  render(<Room />);
  expect(screen.getByText(/Karimov.*PC-07/)).toBeInTheDocument();
  fireEvent.click(button("1 ta bo'sh kompyuter bilan ishlash"));
  expect(screen.getByRole("dialog")).toHaveTextContent("Karimov chiqqach");
  expect(invoke).not.toHaveBeenCalledWith("lesson_start", expect.anything());
  fireEvent.click(button("Kirish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_start", { roomId: "r1", class: null, busy: "skip" }));
});

test("a free room is taken by itself, also when the teacher before goes out", async () => {
  vi.useFakeTimers();
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? { students: [], seats: {}, last_class: null, by_seats: false } : []),
  );
  const starts = () => vi.mocked(invoke).mock.calls.filter(([command]) => command === "lesson_start");
  show({ lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: null });
  await act(() => vi.advanceTimersByTimeAsync(5_000));
  expect(starts()).toEqual([]);
  act(() => useStore.setState((s) => ({ snapshot: { ...s.snapshot!, lesson: null } })));
  await act(() => vi.advanceTimersByTimeAsync(5_000));
  expect(starts()).toEqual([["lesson_start", { roomId: "r1", class: null, busy: "refuse" }]]);
  vi.useRealTimers();
});

test("a room without a computer is not taken", async () => {
  vi.useFakeTimers();
  useStore.setState({ snapshot: snapshot({ pcs: [pc({ online: false, connected: false })] }) });
  render(<Room />);
  await act(() => vi.advanceTimersByTimeAsync(5_000));
  expect(invoke).not.toHaveBeenCalledWith("lesson_start", expect.anything());
  vi.useRealTimers();
});

test("the class is asked only where the students come by their seats", async () => {
  const student = { student_id: "s1", name: "Ali", class: "5-A" };
  const seating: Seating = { students: [student], seats: {}, last_class: "5-A", by_seats: true };
  vi.mocked(invoke).mockImplementation((command) => Promise.resolve(command === "seats_get" ? seating : []));
  show(null);
  fireEvent.click(button("Xonaga kirish"));
  expect(await screen.findByRole("button", { name: "Boshqa xona" })).toBeInTheDocument();
  expect(screen.getByRole("heading", { name: "9-xona" })).toBeInTheDocument();
  // Nobody has a place in this room yet.
  fireEvent.click(button(/^5-A.*O'rinlar belgilanmagan/));
  expect(screen.getByRole("dialog", { name: "5-A sinfi bilan kirilsinmi?" })).toHaveTextContent("o'rinlari belgilanmagan");
  fireEvent.click(inDialog("Bekor qilish"));
  fireEvent.click(button(/^Sinfsiz kirish/));
  expect(screen.getByRole("dialog", { name: "Sinfsiz kirilsinmi?" })).toBeInTheDocument();
  fireEvent.click(inDialog("Bekor qilish"));
  expect(invoke).not.toHaveBeenCalledWith("lesson_start", expect.anything());
  fireEvent.click(button(/^5-A/));
  fireEvent.click(inDialog("Kirish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_start", { roomId: "r1", class: "5-A", busy: "refuse" }));
});

test("going out gives the room back", async () => {
  show(mine);
  fireEvent.click(button("Xonadan chiqish"));
  const dialog = screen.getByRole("dialog");
  expect(invoke).not.toHaveBeenCalledWith("lesson_end");
  fireEvent.click(within(dialog).getByRole("button", { name: "Chiqish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("room_select", { roomId: null }));
  expect(invoke).toHaveBeenCalledWith("lesson_end");
  expect(useStore.getState().selectedRoom).toBeNull();
});

test("a student is assigned and logged out from the page of the seats", async () => {
  const seating: Seating = {
    students: [
      { student_id: "s1", name: "Ali", class: "5-A" },
      { student_id: "s2", name: "Vali", class: "5-B" },
    ],
    seats: {},
    last_class: null,
    by_seats: false,
  };
  vi.mocked(invoke).mockImplementation((command) => Promise.resolve(command === "seats_get" ? seating : []));
  useStore.setState({
    page: "seats",
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [], online: 0, busy: null }],
    snapshot: snapshot({
      lesson: { ...mine, class: "5-B" },
      pcs: [pc({ student: { id: "s1", name: "Ali" } })],
    }),
  });
  render(<Room />);
  const open = async () => fireEvent.click(await screen.findByRole("button", { name: "O'quvchini belgilash: PC-01" }));
  await open();
  await screen.findByRole("dialog");
  fireEvent.click(inDialog("O'quvchini chiqarish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("student_logout", { targets: ["a1"] }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await open();
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByLabelText("Sinf")).toHaveValue("5-B");
  fireEvent.change(within(dialog).getByLabelText("Ism"), { target: { value: "s2" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "O'quvchini belgilash" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("student_assign", { agentPk: "a1", studentId: "s2" }),
  );
});

test("a site, a program and the sound for the whole room", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "launchers_get" ? [{ id: "p1", name: "Paint", exe: "mspaint.exe" }] : []),
  );
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [], online: 0, busy: null }],
    snapshot: snapshot({
      lesson: mine,
      pcs: [
        pc({ active: { exe: "game.exe", title: "" } }),
        pc({ agent_pk: "a2", active: { exe: "explorer.exe", title: "" } }),
      ],
    }),
  });
  render(<Room />);
  fireEvent.click(button("Hammasini tanlash"));
  const called = (command: string, args: object) =>
    waitFor(() => expect(invoke).toHaveBeenCalledWith(command, { targets: "all", ...args }));

  fireEvent.click(tool("Saytni ochish"));
  expect(screen.getByRole("dialog")).toHaveTextContent("2 ta kompyuterga");
  const address = screen.getByLabelText("Sayt manzili");
  fireEvent.change(address, { target: { value: "file:///C:/a" } });
  expect(inDialog("Ochish")).toBeDisabled();
  fireEvent.change(address, { target: { value: "kitob.uz/dars" } });
  fireEvent.click(inDialog("Ochish"));
  await called("site_open", { url: "https://kitob.uz/dars" });

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(tool("Dasturni ishga tushirish"));
  fireEvent.click(await screen.findByRole("button", { name: "Paint" }));
  await called("app_run", { launcherId: "p1" });

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(tool("Dasturni ishga tushirish"));
  const open_now = within(screen.getByRole("region", { name: "Dasturni yopish" })).getAllByRole("button");
  expect(open_now.map((x) => x.textContent)).toEqual(["game1 ta kompyuterda"]);
  fireEvent.click(open_now[0]!);
  expect(invoke).not.toHaveBeenCalledWith("app_close", expect.anything());
  fireEvent.click(within(screen.getByRole("dialog")).getByText("Yopish"));
  await called("app_close", { exe: "game.exe" });

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(tool("Ovozni o'chirish"));
  await called("sound_mute", { on: true });
  patch({ pcs: useStore.getState().snapshot!.pcs.map((x) => ({ ...x, muted: true })) });
  fireEvent.click(tool("Ovozni yoqish"));
  await called("sound_mute", { on: false });
});

test("a refused action leaves what was typed", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    command === "site_open" ? Promise.reject({ code: "bad_rule", params: {} }) : Promise.resolve([]),
  );
  show(mine);
  fireEvent.click(button(/^PC-01/));
  fireEvent.click(tool("Saytni ochish"));
  const dialog = screen.getByRole("dialog");
  fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "example.com" } });
  const send = within(dialog).getByRole("button", { name: "Ochish" });
  fireEvent.click(send);
  // The second click comes before the answer.
  fireEvent.click(send);
  await waitFor(() => expect(useStore.getState().notice?.kind).toBe("error"));
  expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "site_open")).toHaveLength(1);
  expect(within(dialog).getByRole("textbox")).toHaveValue("example.com");
});

test("locking one, then all of them", async () => {
  show(mine);
  patch({ pcs: [pc(), pc({ agent_pk: "a2", pc_name: "PC-02" })] });
  fireEvent.click(button(/^PC-01/));
  expect(button(/^PC-01/)).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(tool("Qulflash"));
  const text = "Diqqat, o'qituvchini tinglang.";
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lock_set", { targets: ["a1"], on: true, text }));
  fireEvent.keyDown(window, { code: "KeyA", key: "a", ctrlKey: true });
  expect(screen.getByText("2 ta tanlandi")).toBeInTheDocument();
  expect(button("Hammasini tanlash")).toBeDisabled();
  fireEvent.click(tool("Qulfdan ochish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lock_set", { targets: "all", on: false, text: "" }));
  fireEvent.keyDown(window, { key: "Escape" });
  expect(screen.queryByText("2 ta tanlandi")).toBeNull();
});

test("the order, what is on the tiles, and their size", async () => {
  show(mine);
  const named = (agent_pk: string, pc_name: string, name?: string) =>
    pc({ agent_pk, pc_name, student: name ? { id: agent_pk, name } : null, site: "a.uz" });
  patch({ pcs: [named("a1", "PC-01"), named("a2", "PC-02", "Vali"), named("a3", "PC-03", "Ali")] });
  const order = () => [...document.querySelectorAll("[data-pk]")].map((x) => x.getAttribute("data-pk"));
  const sort = (from: string, to: string) => {
    fireEvent.click(button(from));
    fireEvent.click(screen.getByRole("menuitemradio", { name: to }));
  };
  expect(order()).toEqual(["a1", "a2", "a3"]);
  // Those without a student are the last both ways.
  sort("Saralash", "A-Z");
  expect(order()).toEqual(["a3", "a2", "a1"]);
  sort("A-Z", "Z-A");
  expect(order()).toEqual(["a2", "a3", "a1"]);
  sort("Z-A", "Sinfdagi joyi bo'yicha");
  expect(order()).toEqual(["a1", "a2", "a3"]);
  expect(screen.getAllByText("a.uz")).toHaveLength(3);
  fireEvent.click(screen.getByRole("checkbox", { name: "Sayt" }));
  expect(screen.queryByText("a.uz")).toBeNull();
  fireEvent.click(button("Kattaroq"));
  expect(useStore.getState().look).toMatchObject({ fit: false, zoom: 210 });
  await act(async () => undefined);
});

test("power asks first", async () => {
  show(mine);
  fireEvent.click(button(/^PC-01/));
  fireEvent.click(tool("Quvvat"));
  fireEvent.click(inDialog("Qayta yuklash"));
  expect(invoke).not.toHaveBeenCalledWith("power_send", expect.anything());
  fireEvent.click(inDialog("Qayta yuklash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("power_send", { targets: ["a1"], action: "restart", delayS: 30 }),
  );
});

test("a screen opens in its own window, also to control it", async () => {
  show(mine);
  fireEvent.doubleClick(button(/^PC-01/));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("view_window", { agentPk: "a1", control: false }));
  fireEvent.click(button(/^PC-01/));
  fireEvent.click(tool("Boshqarish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("view_window", { agentPk: "a1", control: true }));
});

test("nothing opens without a lesson", () => {
  show(null);
  fireEvent.doubleClick(button(/PC-01/));
  expect(invoke).not.toHaveBeenCalledWith("view_window", expect.anything());
  expect(tool("Ekranimni ko'rsatish")).toBeDisabled();
});

test("the microphone", async () => {
  show(mine);
  fireEvent.click(button(/^PC-01/));
  // The test browser has no microphone.
  fireEvent.click(tool("Mikrofon"));
  await waitFor(() => expect(useStore.getState().notice?.text).toMatch(/Mikrofon ochilmadi/));
  expect(invoke).not.toHaveBeenCalledWith("audio_start", expect.anything());
  patch({ audio: true, pcs: [pc({ hears: true })] });
  const off = tool("Mikrofonni o'chirish");
  expect(off).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(off);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("audio_stop"));
});

test("the demonstration", async () => {
  show(mine);
  patch({ pcs: [pc(), pc({ agent_pk: "a2", pc_name: "PC-02" })] });
  fireEvent.click(button(/^PC-01/));
  fireEvent.click(tool("Ekranimni ko'rsatish"));
  fireEvent.click(inDialog("Alohida oynada"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("demo_start", { targets: ["a1"], mode: "window" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(invoke).not.toHaveBeenCalledWith("demo_stop");
  // Another choice of computers takes the place of the one that runs.
  const demo = { mode: "full" as const, shown: 1, targets: 1, level: 1, kbps: 12_340 };
  patch({ demo, pcs: [pc({ watches: true }), pc({ agent_pk: "a2", pc_name: "PC-02" })] });
  expect(tool("Ko'rsatishni to'xtatish")).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(button(/^PC-02/));
  fireEvent.click(tool("Ekranimni ko'rsatish"));
  fireEvent.click(inDialog("Butun ekranda"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("demo_start", { targets: "all", mode: "full" }));
  expect(invoke).toHaveBeenCalledWith("demo_stop");
});

test("computers on the internet", () => {
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [], online: 0, busy: null }],
    snapshot: snapshot({ pcs: [pc({ path: "net" }), pc({ agent_pk: "a2", pc_name: "PC-02" })], relay: true }),
  });
  const { unmount } = render(<Room />);
  fireEvent.click(button("1 tasi internet orqali"));
  expect(screen.getByRole("dialog")).toHaveTextContent(/internet orqali ulangan/);
  expect(screen.queryByText(/Linor Relay/)).toBeNull();
  unmount();

  const away = pc({ online: false, connected: false, path: null });
  useStore.setState({ snapshot: snapshot({ pcs: [away], relay: false }) });
  render(<Room />);
  expect(screen.getByRole("alert")).toHaveTextContent("Linor Relay serveri ham javob bermayapti");
});

test("the other sections, and a form that waits while the room is open", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "launchers_get" ? [{ id: "p1", name: "Paint", exe: "mspaint.exe" }] : []),
  );
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [], online: 0, busy: null }],
    snapshot: snapshot({ lesson: mine, pcs: [pc({ active: { exe: "game.exe", title: "" } })] }),
  });
  render(<Room />);
  const open = (page: Page) => act(async () => useStore.getState().openPage(page));
  await open("web");
  expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Saytlar");
  expect(screen.queryByRole("toolbar")).toBeNull();

  await open("apps");
  fireEvent.click(button("Yopish: game, PC-01"));
  expect(invoke).not.toHaveBeenCalledWith("app_close", expect.anything());
  fireEvent.click(inDialog("Yopish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("app_close", { targets: ["a1"], exe: "game.exe" }));
  fireEvent.click(button("Paint"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("app_run", { targets: "all", launcherId: "p1" }));

  await open("quiz");
  expect(screen.queryByRole("dialog")).toBeNull();
  fireEvent.change(screen.getByLabelText("Savol"), { target: { value: "2 + 2?" } });
  await open("room");
  expect(tool("Qulflash")).toBeInTheDocument();
  await open("quiz");
  expect(screen.getByLabelText("Savol")).toHaveValue("2 + 2?");
});

test("troubles are gathered, and each opens on its tile", async () => {
  show(mine);
  patch({ pcs: [pc(), pc({ agent_pk: "a2", pc_name: "PC-02", problems: ["lock"] })] });
  Element.prototype.scrollIntoView = vi.fn();
  fireEvent.click(button("1 ta muammo"));
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: /^PC-02:/ }));
  fireEvent.click(button("Qayta qulflash"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lock_set", expect.objectContaining({ targets: ["a2"], on: true })));
});

test("tells which cards are on the screen", async () => {
  const observers: { callback: IntersectionObserverCallback; seen: Element[] }[] = [];
  vi.stubGlobal("IntersectionObserver", class {
    seen: Element[] = [];
    constructor(public callback: IntersectionObserverCallback) {
      observers.push(this);
    }
    observe(element: Element) {
      this.seen.push(element);
    }
    disconnect() {}
  });
  show(mine);
  const { callback, seen } = observers.at(-1)!;
  expect(seen).toHaveLength(2);
  const entries = seen.map((target, i) => ({ target, isIntersecting: i === 1 }));
  callback(entries as unknown as IntersectionObserverEntry[], undefined as never);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("thumbs_visible", { agentPks: ["a2"] }));
  vi.unstubAllGlobals();
});

test("an administrator takes a busy room after a question", async () => {
  useStore.setState({ status: status({ access: "deputy" }) });
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? { students: [], seats: {}, last_class: null, by_seats: false } : []),
  );
  show({ lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: null });
  fireEvent.click(button("Majburiy egallash"));
  const dialog = screen.getByRole("dialog");
  expect(dialog).toHaveTextContent("Karimov");
  fireEvent.click(within(dialog).getByRole("button", { name: "Majburiy egallash" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("lesson_start", { roomId: "r1", class: null, busy: "force" }),
  );
});

describe("an interrupted lesson", () => {
  const broken = (over: Partial<RoomSnapshot> = {}, asks = { at_ms: Date.now(), locked: 1 }) => {
    useStore.setState({
      rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [], online: 1, busy: null }],
      snapshot: snapshot({ lesson: { ...mine, class: "7-B", asks }, pcs: [pc({ in_lesson: false })], ...over }),
    });
    render(<Room />);
  };
  const sent = () => vi.mocked(invoke).mock.calls.map(([command]) => command);
  const title = () => screen.queryByRole("heading", { name: "Oldingi sozlamalar tiklansinmi?" });
  const exam = { started_ms: 1, ends_ms: Date.now() + 60_000, ended_ms: null, kept: false, wrong: [], count: 0, violations: [], gaps: [] };

  test("asks and goes on; a computer outside of the lesson is named then", async () => {
    broken();
    expect(title()).toBeInTheDocument();
    expect(screen.getByText(/^9-xona dagi 7-B darsi/)).toBeInTheDocument();
    expect(screen.getByText("1 ta ekran qulflangan")).toBeInTheDocument();
    expect(screen.queryByText(/^Boshqarilmayapti/)).toBeNull();
    fireEvent.click(button("Tiklash"));
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_go_on"));
    act(() => useStore.setState({ snapshot: snapshot({ lesson: mine, pcs: [pc({ in_lesson: false })] }) }));
    expect(title()).toBeNull();
    expect(button("PC-01, boshqarilmayapti")).toBeInTheDocument();
  });

  test("a new start also ends the exam", async () => {
    broken({ exam });
    expect(screen.getByText(/^Imtihon ketmoqda/)).toBeInTheDocument();
    fireEvent.click(button("Yangidan boshlash"));
    expect(sent()).not.toContain("exam_end");
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Yangidan boshlash" }));
    await waitFor(() => expect(sent()).toEqual(expect.arrayContaining(["exam_end", "lesson_end"])));
    expect(sent().indexOf("exam_end")).toBeLessThan(sent().indexOf("lesson_end"));
  });

  test("with nothing to bring back it goes on by itself", async () => {
    broken({}, { at_ms: Date.now(), locked: 0 });
    expect(title()).toBeNull();
    await waitFor(() => expect(sent()).toContain("lesson_go_on"));
  });

  test("one of an earlier day ends by itself, but not in a running exam", async () => {
    const old = { at_ms: Date.now() - 86_400_000, locked: 5 };
    broken({ exam }, old);
    expect(title()).toBeInTheDocument();
    expect(sent()).not.toContain("lesson_end");
    act(() => useStore.setState((s) => ({ snapshot: { ...s.snapshot!, exam: null } })));
    await waitFor(() => expect(sent()).toContain("lesson_end"));
    expect(sent()).not.toContain("lesson_go_on");
  });
});
