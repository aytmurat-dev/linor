import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { useStore } from "../store";
import { pc, snapshot } from "../testing";
import { viewedPc } from "../api";
import { ViewPage } from "./ViewPage";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: class {
    constructor(public onmessage: (message: unknown) => void) {}
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
const here = { label: "view-1", close: vi.fn(() => Promise.resolve()), setFullscreen: vi.fn(() => Promise.resolve()) };
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => here }));
const { invoke } = await import("@tauri-apps/api/core");

const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null, asks: null };
const madina = { id: "s1", name: "Karimova Madina", class: "7-B" };
const room = snapshot({ lesson, pcs: [pc({ student: madina }), pc({ agent_pk: "b2", pc_name: "PC-02" }), pc({ agent_pk: "c3", pc_name: "PC-03", in_lesson: false })] });
let refuse: string | undefined;

beforeEach(() => {
  refuse = undefined;
  useStore.setState({ snapshot: null, notice: null });
  here.close.mockClear();
  vi.mocked(invoke).mockReset().mockImplementation((command) => {
    if (command === "settings_get") return Promise.resolve({ lang: "uz-Latn", my_name: "U", demo_mbps: null });
    if (command === "room_state") return Promise.resolve(room);
    if (command === "view_turn") return Promise.resolve(true);
    if (command === "view_open" && refuse !== undefined) {
      return Promise.reject({ code: refuse, params: {} });
    }
    return Promise.resolve([]);
  });
});
afterEach(() => {
  vi.useRealTimers();
  location.hash = "";
});
const button = (name: string) => screen.getByRole("button", { name });
const opened = () =>
  vi.mocked(invoke).mock.calls.filter(([c]) => c === "view_open").map(([, args]) => args as {
    agentPk: string;
    ended: { onmessage: (code: string) => void };
  });
const show = (control = false) => render(<ViewPage first="a1" control={control} />);

test("the address of the window says what it shows", () => {
  location.hash = "#ab12+control";
  expect(viewedPc()).toEqual({ agentPk: "ab12", control: true });
  location.hash = "#ab12";
  expect(viewedPc()).toEqual({ agentPk: "ab12", control: false });
});

test("one student with the tools of the room, and nothing to set about the picture", async () => {
  show();
  expect(await screen.findByRole("heading", { name: "Karimova Madina" })).toBeInTheDocument();
  await waitFor(() => expect(button("Birga boshqarish")).toBeEnabled());
  // The language and the state of the room do not open the stream again.
  expect(opened()).toHaveLength(1);
  for (const gone of ["Yangilash", "Tejamkor", "Tez", "Aniq", "Ekranni ko'rish", "Boshqarish"])
    expect(screen.queryByRole("button", { name: gone })).toBeNull();

  fireEvent.click(button("Qulflash"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("lock_set", { targets: ["a1"], on: true, text: "Diqqat, o'qituvchini tinglang." }),
  );
  act(() => useStore.setState({ snapshot: { ...room, pcs: [{ ...room.pcs[0]!, locked: true }] } }));
  expect(screen.getByText(/O'quvchi ekranida: Diqqat/)).toBeInTheDocument();
  fireEvent.click(button("Xonaga qaytish"));
  await waitFor(() => expect(here.close).toHaveBeenCalled());
});

test("the window goes on to the next student", async () => {
  show();
  // The computer outside of the lesson is not in the row.
  expect(await screen.findByText("1 / 2")).toBeInTheDocument();
  fireEvent.click(button("Keyingi: PC-02"));
  expect(await screen.findByRole("heading", { name: "PC-02" })).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("view_turn", { agentPk: "b2" });
  await waitFor(() => expect(opened().map((o) => o.agentPk)).toEqual(["a1", "b2"]));
  expect(location.hash).toBe("#b2");
  // The end of the first stream is not news any more.
  act(() => opened()[0]!.ended.onmessage("view_lost"));
  expect(screen.queryByRole("alert")).toBeNull();
});

test("a lost picture comes back by itself and with the button", async () => {
  refuse = "view_busy";
  vi.useFakeTimers({ shouldAdvanceTime: true });
  show();
  expect(await screen.findByText(/boshqa oynada/)).toBeInTheDocument();
  refuse = undefined;
  await act(() => vi.advanceTimersByTimeAsync(3_000));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  expect(opened()).toHaveLength(2);

  act(() => opened()[1]!.ended.onmessage("view_lost"));
  expect(screen.getByRole("alert")).toBeInTheDocument();
  fireEvent.click(button("Qayta ulanish"));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());

  // Without the room it waits for the room.
  act(() => useStore.setState({ snapshot: { ...room, lesson: null } }));
  act(() => opened()[2]!.ended.onmessage("no_lesson"));
  expect(screen.getByRole("alert")).toHaveTextContent("Siz xonada emassiz.");
  await act(() => vi.advanceTimersByTimeAsync(60_000));
  expect(opened()).toHaveLength(3);
  act(() => useStore.setState({ snapshot: room }));
  await act(() => vi.advanceTimersByTimeAsync(15_000));
  expect(opened()).toHaveLength(4);
});

test("a computer where nobody signed in gets its student here", async () => {
  refuse = "view_no_user";
  const answer = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation((command, ...rest) =>
    command === "seats_get"
      ? Promise.resolve({ students: [{ student_id: "s2", name: "Aliyev Vali", class: "7-B" }], seats: {} })
      : answer(command, ...rest),
  );
  show();
  expect(await screen.findByRole("alert")).toHaveTextContent("Kompyuter yoniq, lekin unga hech kim kirmagan.");
  fireEvent.click(button("O'quvchini belgilash"));
  const dialog = await screen.findByRole("dialog");
  fireEvent.click(within(dialog).getByRole("button", { name: /Aliyev Vali/ }));
  fireEvent.click(within(dialog).getByRole("button", { name: "Belgilash" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("student_assign", { agentPk: "a1", studentId: "s2" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

test("control that was asked in the room begins with the picture", async () => {
  show(true);
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("input_start", expect.objectContaining({ agentPk: "a1", mode: "shared" })),
  );
});

test("a locked screen is opened for the control, and a lock ends it", async () => {
  const locked = { ...room, pcs: [{ ...room.pcs[0]!, locked: true }] };
  show();
  await waitFor(() => expect(button("Birga boshqarish")).toBeEnabled());
  act(() => useStore.setState({ snapshot: locked }));
  fireEvent.click(button("Birga boshqarish"));
  await waitFor(() => expect(button("Birga boshqarish")).toHaveAttribute("aria-pressed", "true"));
  expect(invoke).toHaveBeenCalledWith("lock_set", { targets: ["a1"], on: false, text: "" });
  act(() => useStore.setState({ snapshot: room }));
  expect(button("Birga boshqarish")).toHaveAttribute("aria-pressed", "true");
  act(() => useStore.setState({ snapshot: locked }));
  expect(button("Ko'rish")).toHaveAttribute("aria-pressed", "true");
  expect(invoke).toHaveBeenCalledWith("input_stop", { agentPk: "a1" });
});

test("the whole screen hides the tools", async () => {
  show();
  await waitFor(() => expect(button("Qulflash")).toBeEnabled());
  fireEvent.keyDown(window, { key: "F11" });
  await waitFor(() => expect(screen.queryByRole("button", { name: "Qulflash" })).toBeNull());
  expect(here.setFullscreen).toHaveBeenCalledWith(true);
  fireEvent.click(button("To'liq ekrandan chiqish"));
  await waitFor(() => expect(button("Qulflash")).toBeInTheDocument());
});

test("the mouse and the keyboard go to the student", async () => {
  show();
  await waitFor(() => expect(button("Birga boshqarish")).toBeEnabled());
  fireEvent.click(button("To'liq boshqarish"));
  await waitFor(() => expect(button("To'liq boshqarish")).toHaveAttribute("aria-pressed", "true"));
  const [, args] = vi.mocked(invoke).mock.calls.find(([c]) => c === "input_start")!;
  expect(args).toMatchObject({ agentPk: "a1", mode: "exclusive" });
  const events = () =>
    vi.mocked(invoke).mock.calls.filter(([c]) => c === "input_send").flatMap(([, a]) => (a as { events: unknown[] }).events);
  const box = screen.getByTestId("cursor").parentElement!;
  fireEvent.keyDown(box, { code: "KeyA", key: "a" });
  fireEvent.keyUp(box, { code: "KeyA", key: "a" });
  await waitFor(() =>
    expect(events()).toEqual([
      { k: "key", vk: 65, down: true },
      { k: "key", vk: 65, down: false },
    ]),
  );
  // The computer has ended the control.
  act(() => (args as { ended: { onmessage: () => void } }).ended.onmessage());
  expect(button("To'liq boshqarish")).toHaveAttribute("aria-pressed", "false");
  fireEvent.keyDown(box, { code: "KeyB", key: "b" });
  expect(events()).toHaveLength(2);

  // A picture that ends takes the control with it, and the window says so.
  fireEvent.click(button("Birga boshqarish"));
  await waitFor(() => expect(button("Birga boshqarish")).toHaveAttribute("aria-pressed", "true"));
  act(() => opened()[0]!.ended.onmessage("view_lost"));
  expect(screen.getByRole("alert")).toHaveTextContent("PC-01 bilan aloqa uzildi. Boshqarish ham to'xtadi.");
});
