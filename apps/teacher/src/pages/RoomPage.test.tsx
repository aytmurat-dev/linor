import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { LessonInfo, Seating } from "../api";
import { useStore } from "../store";
import { pc, snapshot, status } from "../testing";
import { elapsed, RoomPage } from "./RoomPage";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const mine: LessonInfo = { lesson_id: "l", mine: true, owner_name: null, started_ms: Date.now(), class: null, asks: false };

function show(lesson: LessonInfo | null) {
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({
      lesson,
      pcs: [pc(), pc({ agent_pk: "a2", pc_name: "PC-02", online: false, connected: false })],
    }),
  });
  render(<RoomPage roomId="r1" />);
}
const button = (name: string | RegExp) => screen.getByRole("button", { name });

beforeEach(() =>
  vi.mocked(invoke).mockReset().mockImplementation((command) =>
    Promise.resolve(command === "guard_now" ? { active: null, hosts: [] } : []),
  ),
);

test("tools need a lesson", () => {
  show(null);
  expect(screen.getByText("1/2 onlayn")).toBeInTheDocument();
  expect(button("Hammasini qulflash")).toBeDisabled();
  expect(button("Darsni boshlash")).toBeEnabled();
});

test("a busy room cannot be taken", () => {
  show({ lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: false });
  expect(screen.getByText(/Karimov/)).toBeInTheDocument();
  expect(button("Darsni boshlash")).toBeDisabled();
  expect(screen.queryByRole("button", { name: "Majburiy egallash" })).toBeNull();
});

test("a lesson begins without the computers of another teacher", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? { students: [], seats: {}, last_class: null } : []),
  );
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({
      lesson: { lesson_id: "x", mine: false, owner_name: "Karimov", started_ms: null, class: null, asks: false },
      pcs: [pc({ pc_name: "PC-07", busy_owner: "Karimov" }), pc({ agent_pk: "a2" })],
    }),
  });
  render(<RoomPage roomId="r1" />);
  expect(screen.getByText(/Karimov.*PC-07/)).toBeInTheDocument();
  fireEvent.click(button("Bo'sh kompyuterlar bilan boshlash"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_start", { roomId: "r1", class: null, busy: "skip" }));
});

test("a lesson begins with a class, or without the question when there are no students", async () => {
  const student = { student_id: "s1", name: "Ali", class: "5-A" };
  let seating: Seating = { students: [student], seats: {}, last_class: "5-A" };
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(command === "seats_get" ? seating : command === "guard_now" ? { active: null, hosts: [] } : []),
  );
  show(null);
  fireEvent.click(button("Darsni boshlash"));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByLabelText("Sinf")).toHaveValue("5-A");
  fireEvent.click(within(dialog).getByRole("button", { name: "Darsni boshlash" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_start", { roomId: "r1", class: "5-A", busy: "refuse" }));
  await waitFor(() => expect(button("Darsni boshlash")).toBeEnabled());

  seating = { students: [], seats: {}, last_class: null };
  fireEvent.click(button("Darsni boshlash"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_start", { roomId: "r1", class: null, busy: "refuse" }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});

test("a student is assigned and logged out from the menu of a card", async () => {
  const seating: Seating = {
    students: [
      { student_id: "s1", name: "Ali", class: "5-A" },
      { student_id: "s2", name: "Vali", class: "5-B" },
    ],
    seats: {},
    last_class: null,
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
  render(<RoomPage roomId="r1" />);
  fireEvent.contextMenu(button(/Ali/));
  fireEvent.click(screen.getByRole("menuitem", { name: "O'quvchini chiqarish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("student_logout", { targets: ["a1"] }));
  fireEvent.contextMenu(button(/Ali/));
  fireEvent.click(screen.getByRole("menuitem", { name: "O'quvchini belgilash" }));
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
  render(<RoomPage roomId="r1" />);
  const tool = (name: string) => {
    fireEvent.click(button("Asboblar"));
    fireEvent.click(screen.getByRole("menuitem", { name }));
  };
  const called = (command: string, args: object) =>
    waitFor(() => expect(invoke).toHaveBeenCalledWith(command, { targets: "all", ...args }));

  tool("Saytni ochish");
  const address = screen.getByLabelText("Sayt manzili");
  fireEvent.change(address, { target: { value: "file:///C:/a" } });
  expect(button("Ochish")).toBeDisabled();
  fireEvent.change(address, { target: { value: "kitob.uz/dars" } });
  fireEvent.click(button("Ochish"));
  await called("site_open", { url: "https://kitob.uz/dars" });

  tool("Dasturni ishga tushirish");
  expect(await screen.findByRole("option", { name: "Paint" })).toBeInTheDocument();
  fireEvent.click(button("Ishga tushirish"));
  await called("app_run", { launcherId: "p1" });

  tool("Dasturni yopish");
  expect(screen.getAllByRole("option")).toHaveLength(1);
  fireEvent.click(button("Yopish"));
  await called("app_close", { exe: "game.exe" });

  tool("Ovozni o'chirish");
  await called("sound_mute", { on: true });
});

test("a refused action leaves what was typed", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    command === "site_open" ? Promise.reject({ code: "bad_rule", params: {} }) : Promise.resolve([]),
  );
  show(mine);
  fireEvent.click(button("Asboblar"));
  fireEvent.click(screen.getByRole("menuitem", { name: "Saytni ochish" }));
  const dialog = screen.getByRole("dialog");
  fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "example.com" } });
  const send = within(dialog).getAllByRole("button").at(-1)!;
  fireEvent.click(send);
  // The second click comes before the answer.
  fireEvent.click(send);
  await waitFor(() => expect(useStore.getState().notice?.kind).toBe("error"));
  expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "site_open")).toHaveLength(1);
  expect(within(dialog).getByRole("textbox")).toHaveValue("example.com");
});

test("locking all, then a selection", async () => {
  show(mine);
  fireEvent.click(button("Hammasini qulflash"));
  fireEvent.click(button("Qulflash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("lock_set", {
      targets: "all",
      on: true,
      text: "Diqqat, o'qituvchini tinglang.",
    }),
  );
  fireEvent.click(button(/PC-01/));
  fireEvent.click(button(/PC-02/), { ctrlKey: true });
  expect(screen.getByText("2 ta tanlandi")).toBeInTheDocument();
  fireEvent.click(button("Ochish"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("lock_set", { targets: ["a1", "a2"], on: false, text: "" }),
  );
});

test("a card opens the side panel", async () => {
  show(mine);
  fireEvent.click(button(/PC-01/), { ctrlKey: true });
  expect(screen.getByRole("heading", { name: "Internet" })).toBeInTheDocument();
  fireEvent.click(button(/PC-01/));
  expect(await screen.findByText("Faol dastur yo'q.")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("guard_now", { agentPk: "a1" });
  fireEvent.click(button("Yopish"));
  expect(screen.getByRole("heading", { name: "Internet" })).toBeInTheDocument();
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
  fireEvent.contextMenu(button(/PC-01/));
  fireEvent.click(screen.getByRole("menuitem", { name: "Qayta yuklash" }));
  expect(invoke).not.toHaveBeenCalledWith("power_send", expect.anything());
  fireEvent.click(button("Qayta yuklash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("power_send", { targets: ["a1"], action: "restart", delayS: 30 }),
  );
});

test("elapsed time", () => {
  expect(elapsed(0, 65_000)).toBe("01:05");
  expect(elapsed(0, 3_725_000)).toBe("1:02:05");
  expect(elapsed(1000, 0)).toBe("00:00");
});

test("screens are switched and opened", async () => {
  show(mine);
  const screens = button("Ekranlar");
  expect(screens).toHaveAttribute("aria-pressed", "false");
  expect(screen.queryByRole("group", { name: "Rasm o'lchami" })).toBeNull();
  fireEvent.click(screens);
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("thumbs_set", { on: true }));
  act(() => useStore.setState((s) => ({ snapshot: { ...s.snapshot!, thumbs: true, kbps: 3200 } })));
  expect(screens).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByText("Rasmlar tezligi: 3.2 Mbit/s")).toBeInTheDocument();
  fireEvent.click(button("Katta"));
  const grid = button(/PC-01/).parentElement!;
  expect(grid.style.gridTemplateColumns).toContain("320px");
  fireEvent.doubleClick(button(/PC-01/));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("view_window", { agentPk: "a1" }));
});

test("nothing opens without a lesson", () => {
  show(null);
  fireEvent.doubleClick(button(/PC-01/));
  expect(invoke).not.toHaveBeenCalledWith("view_window", expect.anything());
  expect(button("Ekranlar")).toBeDisabled();
  expect(button("Ekranni ko'rsatish")).toBeDisabled();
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
  fireEvent.click(button("Ekranni ko'rsatish"));
  expect(screen.queryByRole("option", { name: /Tanlanganlarga/ })).toBeNull();
  fireEvent.click(button("Ko'rsatishni boshlash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("demo_start", { targets: "all", mode: "full" }),
  );
  fireEvent.click(button(/PC-01/));
  fireEvent.click(button("Ekranni ko'rsatish"));
  fireEvent.change(screen.getByLabelText("Ko'rinishi"), { target: { value: "window" } });
  fireEvent.click(button("Ko'rsatishni boshlash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("demo_start", { targets: ["a1"], mode: "window" }),
  );
  const demo = { mode: "full" as const, shown: 1, targets: 2, level: 1, kbps: 12_340 };
  act(() => useStore.setState((s) => ({ snapshot: { ...s.snapshot!, demo } })));
  expect(button("Ekranni ko'rsatish")).toBeDisabled();
});

test("computers on the internet", () => {
  useStore.setState({
    rooms: [{ room_id: "r1", name: "9-xona", active: 2, classes: [] }],
    snapshot: snapshot({ pcs: [pc({ path: "net" }), pc({ agent_pk: "a2", pc_name: "PC-02" })], relay: true }),
  });
  const { unmount } = render(<RoomPage roomId="r1" />);
  expect(screen.getByText(/Ba'zi kompyuterlar internet orqali ulangan/)).toBeInTheDocument();
  expect(button(/PC-01/)).toHaveTextContent("Internet");
  expect(button(/PC-02/)).toHaveTextContent("LAN");
  expect(screen.queryByText(/Linor Relay/)).toBeNull();
  unmount();

  const away = pc({ online: false, connected: false, path: null });
  useStore.setState({ snapshot: snapshot({ pcs: [away], relay: false }) });
  render(<RoomPage roomId="r1" />);
  expect(screen.getByRole("alert")).toHaveTextContent("Linor Relay serveri ham javob bermayapti");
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
    Promise.resolve(command === "seats_get" ? { students: [], seats: {}, last_class: null } : []),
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
  render(<RoomPage roomId="r1" />);
  const dialog = screen.getByRole("dialog", { name: "Dars davom etsinmi?" });
  expect(screen.queryByText(/^Darsda emas/)).toBeNull();
  fireEvent.click(within(dialog).getByRole("button", { name: "Davom ettirish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("lesson_go_on"));
  act(() =>
    useStore.setState({ snapshot: snapshot({ lesson: mine, pcs: [pc({ in_lesson: false })] }) }),
  );
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByText(/^Darsda emas: PC-01/)).toBeInTheDocument();
});
