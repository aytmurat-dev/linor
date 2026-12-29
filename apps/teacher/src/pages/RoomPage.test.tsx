import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { LessonInfo, Seating } from "../api";
import { useStore, type Page } from "../store";
import { pc, snapshot, status } from "../testing";
import { Band } from "../components/Band";
import { Topbar } from "../components/Topbar";
import { RoomPage } from "./RoomPage";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const mine: LessonInfo = { lesson_id: "l", mine: true, owner_name: null, started_ms: Date.now(), class: null, asks: false };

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
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({
      lesson,
      pcs: [pc(), pc({ agent_pk: "a2", pc_name: "PC-02", online: false, connected: false })],
    }),
  });
  render(<Room />);
}
const inDialog = (name: string) => within(screen.getByRole("dialog")).getByRole("button", { name });
const button = (name: string | RegExp) => screen.getByRole("button", { name });

beforeEach(() => {
  useStore.setState({ page: "room", selectedRoom: "r1", selection: [], lockText: null });
  vi.mocked(invoke).mockReset().mockImplementation((command) =>
    Promise.resolve(command === "guard_now" ? { active: null, hosts: [] } : []),
  );
});

test("tools need a lesson", () => {
  show(null);
  expect(screen.getByText("1/2 onlayn")).toBeInTheDocument();
  expect(button("Xabar")).toBeDisabled();
  expect(screen.queryByRole("button", { name: "Ekranlar qulf" })).toBeNull();
  expect(button("Xonaga kirish")).toBeEnabled();
});

test("a busy room cannot be taken", () => {
  show({ lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: false });
  expect(screen.getByText(/Karimov/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Xonaga kirish" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Majburiy egallash" })).toBeNull();
});

test("a lesson begins without the computers of another teacher", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? { students: [], seats: {}, last_class: null, by_seats: false } : []),
  );
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({
      lesson: { lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: false },
      pcs: [pc({ pc_name: "PC-07", busy_owner: "Karimov" }), pc({ agent_pk: "a2" })],
    }),
  });
  render(<Room />);
  expect(screen.getByText(/Karimov.*PC-07/)).toBeInTheDocument();
  fireEvent.click(button("Bo'sh kompyuterlar bilan ishlash"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_start", { roomId: "r1", class: null, busy: "skip" }));
});

test("a free room is taken by itself, also when the teacher before goes out", async () => {
  vi.useFakeTimers();
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? { students: [], seats: {}, last_class: null, by_seats: false } : []),
  );
  const starts = () => vi.mocked(invoke).mock.calls.filter(([command]) => command === "lesson_start");
  show({ lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: false });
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
  expect(await screen.findByRole("heading", { name: "9-xona: qaysi sinf keldi?" })).toBeInTheDocument();
  expect(button(/^5-A/)).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(button("Xonaga kirish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_start", { roomId: "r1", class: "5-A", busy: "refuse" }));
});

test("going out gives the room back", async () => {
  show(mine);
  expect(screen.getByRole("status")).toHaveTextContent("Xona sizda");
  fireEvent.click(button("Xonadan chiqish"));
  const dialog = screen.getByRole("dialog");
  expect(invoke).not.toHaveBeenCalledWith("lesson_end");
  fireEvent.click(within(dialog).getByRole("button", { name: "Xonadan chiqish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("room_select", { roomId: null }));
  expect(invoke).toHaveBeenCalledWith("lesson_end");
  expect(useStore.getState().selectedRoom).toBeNull();
});

test("a student is assigned and logged out from the panel of a computer", async () => {
  const seating: Seating = {
    students: [
      { student_id: "s1", name: "Ali", class: "5-A" },
      { student_id: "s2", name: "Vali", class: "5-B" },
    ],
    seats: {},
    last_class: null,
    by_seats: false,
  };
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? seating : command === "guard_now" ? { active: null, hosts: [] } : []),
  );
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({
      lesson: { ...mine, class: "5-B" },
      pcs: [pc({ student: { id: "s1", name: "Ali" } })],
    }),
  });
  render(<Room />);
  fireEvent.click(button(/^Ali/));
  fireEvent.click(button("O'quvchini chiqarish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("student_logout", { targets: ["a1"] }));
  fireEvent.click(button("O'quvchini belgilash"));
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
    Promise.resolve(
      command === "launchers_get" ? [{ id: "p1", name: "Paint" }] : command === "guard_now" ? { active: null, hosts: [] } : [],
    ),
  );
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({
      lesson: mine,
      pcs: [
        pc({ active: { exe: "game.exe", title: "" } }),
        pc({ agent_pk: "a2", active: { exe: "explorer.exe", title: "" } }),
      ],
    }),
  });
  render(<Room />);
  const called = (command: string, args: object) =>
    waitFor(() => expect(invoke).toHaveBeenCalledWith(command, { targets: "all", ...args }));

  fireEvent.click(button("Sayt ochish"));
  const address = screen.getByLabelText("Sayt manzili");
  fireEvent.change(address, { target: { value: "file:///C:/a" } });
  const open = () => within(screen.getByRole("dialog")).getByRole("button", { name: "Ochish" });
  expect(open()).toBeDisabled();
  fireEvent.change(address, { target: { value: "kitob.uz/dars" } });
  fireEvent.click(open());
  await called("site_open", { url: "https://kitob.uz/dars" });

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(button("Dastur"));
  fireEvent.click(await screen.findByRole("button", { name: "Paint" }));
  await called("app_run", { launcherId: "p1" });

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(button("Dastur"));
  const open_now = within(screen.getByRole("region", { name: "Dasturni yopish" })).getAllByRole("button");
  expect(open_now.map((x) => x.textContent)).toEqual(["game.exe1 ta kompyuterda"]);
  fireEvent.click(open_now[0]!);
  await called("app_close", { exe: "game.exe" });

  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  for (const [name, on] of [["Ovozni o'chirish", true], ["Ovozni yoqish", false]] as const) {
    fireEvent.click(button("Ovoz"));
    fireEvent.click(button(name));
    await called("sound_mute", { on });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  }
});

test("a refused action leaves what was typed", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    command === "site_open" ? Promise.reject({ code: "bad_rule", params: {} }) : Promise.resolve([]),
  );
  show(mine);
  fireEvent.click(button("Sayt ochish"));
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

test("locking all, then a selection", async () => {
  show(mine);
  expect(screen.getByText("Hammaga")).toBeInTheDocument();
  fireEvent.click(button("Ekranlar qulf"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("lock_set", {
      targets: "all",
      on: true,
      text: "Diqqat, o'qituvchini tinglang.",
    }),
  );
  fireEvent.click(button(/PC-01/));
  fireEvent.click(button(/PC-02/));
  expect(screen.getByText("2 ta tanlandi")).toBeInTheDocument();
  fireEvent.click(button("Ochish"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("lock_set", { targets: ["a1", "a2"], on: false, text: "" }),
  );
});

test("a card opens the side panel", async () => {
  show(mine);
  fireEvent.click(button(/PC-01/));
  expect(await screen.findByText("Faol dastur yo'q.")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("guard_now", { agentPk: "a1" });
  fireEvent.click(button("Yopish"));
  expect(screen.queryByRole("region", { name: "PC-01" })).toBeNull();
  // A second press takes the choice back.
  fireEvent.click(button(/PC-01/));
  fireEvent.click(button(/PC-01/));
  expect(screen.getByText("Hammaga")).toBeInTheDocument();
});

test("requests stay in sight beside the panel of a computer", async () => {
  show(mine);
  const request = { agent_pk: "a2", ts_ms: 0, pc_name: "PC-02", host: "a.uz", hard: null };
  act(() => {
    const now = useStore.getState().snapshot!;
    useStore.setState({ snapshot: { ...now, requests: [request] } });
  });
  fireEvent.click(button(/^PC-01/));
  expect(await screen.findByText("Faol dastur yo'q.")).toBeInTheDocument();
  fireEvent.click(button("Ruxsat berish: PC-02, a.uz"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("layer_set", { change: { t: "add", list: "allow", text: "a.uz" } }),
  );
});

test("power asks first", async () => {
  show(mine);
  fireEvent.click(button(/PC-01/));
  fireEvent.click(button("Quvvat"));
  fireEvent.click(inDialog("Qayta yuklash"));
  expect(invoke).not.toHaveBeenCalledWith("power_send", expect.anything());
  fireEvent.click(inDialog("Qayta yuklash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("power_send", { targets: ["a1"], action: "restart", delayS: 30 }),
  );
});

test("screens are switched and opened", async () => {
  show(mine);
  const screens = button("Rasmlar");
  expect(screens).toHaveAttribute("aria-pressed", "false");
  fireEvent.click(screens);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("thumbs_set", { on: true }));
  act(() => useStore.setState((s) => ({ snapshot: { ...s.snapshot!, thumbs: true, kbps: 3200 } })));
  expect(screens).toHaveAttribute("aria-pressed", "true");
  expect(screens).toHaveAttribute("title", "Rasmlar tezligi: 3.2 Mbit/s");
  fireEvent.doubleClick(button(/PC-01/));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("view_window", { agentPk: "a1" }));
});

test("nothing opens without a lesson", () => {
  show(null);
  fireEvent.doubleClick(button(/PC-01/));
  expect(invoke).not.toHaveBeenCalledWith("view_window", expect.anything());
  expect(button("Rasmlar")).toBeDisabled();
  expect(screen.queryByRole("button", { name: "Ekranimni ko'rsatish" })).toBeNull();
});

test("the microphone", async () => {
  show(mine);
  const microphone = button("Mikrofon");
  // The test browser has no microphone.
  fireEvent.click(microphone);
  await waitFor(() => expect(useStore.getState().notice?.text).toMatch(/Mikrofon ochilmadi/));
  expect(invoke).not.toHaveBeenCalledWith("audio_start");
  act(() => useStore.setState((s) => ({ snapshot: { ...s.snapshot!, audio: true } })));
  expect(microphone).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(microphone);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("audio_stop"));
});

test("the demonstration", async () => {
  show(mine);
  fireEvent.click(button("Ekranimni ko'rsatish"));
  expect(screen.queryByRole("option", { name: /Tanlanganlarga/ })).toBeNull();
  fireEvent.click(button("Ko'rsatishni boshlash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("demo_start", { targets: "all", mode: "full" }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(button(/PC-01/));
  fireEvent.click(button("Ekranimni ko'rsatish"));
  fireEvent.change(screen.getByLabelText("Ko'rinishi"), { target: { value: "window" } });
  fireEvent.click(button("Ko'rsatishni boshlash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("demo_start", { targets: ["a1"], mode: "window" }),
  );
  const demo = { mode: "full" as const, shown: 1, targets: 2, level: 1, kbps: 12_340 };
  act(() => useStore.setState((s) => ({ snapshot: { ...s.snapshot!, demo } })));
  expect(button("Ekranimni ko'rsatish")).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(button("Erkin ish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("demo_stop"));
});

test("computers on the internet", () => {
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({ pcs: [pc({ path: "net" }), pc({ agent_pk: "a2", pc_name: "PC-02" })], relay: true }),
  });
  const { unmount } = render(<Room />);
  expect(screen.getByText(/Ba'zi kompyuterlar internet orqali ulangan/)).toBeInTheDocument();
  expect(button(/PC-01/)).toHaveTextContent("Internet");
  expect(button(/PC-02/)).not.toHaveTextContent("Internet");
  expect(screen.queryByText(/Linor Relay/)).toBeNull();
  unmount();

  const away = pc({ online: false, connected: false, path: null });
  useStore.setState({ snapshot: snapshot({ pcs: [away], relay: false }) });
  render(<Room />);
  expect(screen.getByRole("alert")).toHaveTextContent("Linor Relay serveri ham javob bermayapti");
});

test("the other sections, and a form that waits while the room is open", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "launchers_get" ? [{ id: "p1", name: "Paint" }] : []),
  );
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({ lesson: mine, pcs: [pc({ active: { exe: "game.exe", title: "" } })] }),
  });
  render(<Room />);
  const open = (page: Page) => act(async () => useStore.getState().openPage(page));
  await open("web");
  expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Saytlar");
  expect(screen.queryByRole("toolbar")).toBeNull();

  await open("apps");
  fireEvent.click(button("Yopish: game.exe"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("app_close", { targets: "all", exe: "game.exe" }));
  fireEvent.click(button("Paint"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("app_run", { targets: "all", launcherId: "p1" }));

  await open("quiz");
  expect(screen.queryByRole("dialog")).toBeNull();
  fireEvent.change(screen.getByLabelText("Savol"), { target: { value: "2 + 2?" } });
  await open("room");
  expect(screen.getByRole("toolbar")).toBeInTheDocument();
  await open("quiz");
  expect(screen.getByLabelText("Savol")).toHaveValue("2 + 2?");
  // Leaving the form without saving empties it.
  fireEvent.click(button("Bekor qilish"));
  fireEvent.click(button("Saqlamasdan chiqish"));
  expect(useStore.getState().page).toBe("room");
  await open("quiz");
  expect(screen.getByLabelText("Savol")).toHaveValue("");
});

test("what ends with the visit is listed", () => {
  const layer = { mode: "inherit" as const, allow: ["a.uz"], block: ["b.uz"], duration_ms: 1, open_categories: [], block_exe: ["game.exe"], dev_mode: false, sticky: false };
  useStore.setState({
    snapshot: snapshot({ lesson: mine, pcs: [pc({ locked: true })], layer: { layer, template_id: null } }),
  });
  render(<Room />);
  const list = within(screen.getByRole("region", { name: "Hozir siz o'zgartirgan" }));
  expect(list.getAllByRole("listitem").map((x) => x.textContent)).toEqual([
    "Yopilgan: b.uz, game.exe",
    "Ochilgan: a.uz",
    "1 ta ekran qulflangan",
  ]);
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
  show({ lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: false });
  fireEvent.click(button("Majburiy egallash"));
  const dialog = screen.getByRole("dialog");
  expect(dialog).toHaveTextContent("Karimov");
  fireEvent.click(within(dialog).getByRole("button", { name: "Majburiy egallash" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("lesson_start", { roomId: "r1", class: null, busy: "force" }),
  );
});

test("an interrupted lesson asks, and a computer outside of the lesson is named", async () => {
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({ lesson: { ...mine, asks: true }, pcs: [pc({ in_lesson: false })] }),
  });
  render(<Room />);
  const dialog = screen.getByRole("dialog", { name: "Oldingi sozlamalar tiklansinmi?" });
  expect(screen.queryByText(/^Boshqarilmayapti/)).toBeNull();
  fireEvent.click(within(dialog).getByRole("button", { name: "Tiklash" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_go_on"));
  act(() =>
    useStore.setState({ snapshot: snapshot({ lesson: mine, pcs: [pc({ in_lesson: false })] }) }),
  );
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByText(/^Boshqarilmayapti: PC-01/)).toBeInTheDocument();
});
