import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { useStore } from "../store";
import { pc, snapshot } from "../testing";
import { ViewPage } from "./ViewPage";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: class {
    constructor(public onmessage: (message: unknown) => void) {}
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => undefined)) }));
const { invoke } = await import("@tauri-apps/api/core");

const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null };
const room = snapshot({ lesson, pcs: [pc()], thumbs: true });
let refuse: string | undefined;

beforeEach(() => {
  refuse = undefined;
  useStore.setState({ snapshot: null, notice: null });
  vi.mocked(invoke).mockReset().mockImplementation((command) => {
    if (command === "settings_get") return Promise.resolve({ lang: "uz-Latn", my_name: "U", demo_mbps: null });
    if (command === "room_state") return Promise.resolve(room);
    if (command === "view_open" && refuse !== undefined) {
      return Promise.reject({ code: refuse, params: {} });
    }
    return Promise.resolve([]);
  });
});
const button = (name: string) => screen.getByRole("button", { name });
const opened = () =>
  vi.mocked(invoke).mock.calls.filter(([c]) => c === "view_open").map(([, args]) => args as {
    preset: string;
    ended: { onmessage: (code: string) => void };
  });

test("changes the preset, refreshes and locks", async () => {
  render(<ViewPage agentPk="a1" />);
  expect(await screen.findByRole("heading", { name: "PC-01" })).toBeInTheDocument();
  await waitFor(() => expect(button("Yangilash")).toBeEnabled());
  // The language and the state of the room do not open the stream again.
  expect(opened().map((o) => o.preset)).toEqual(["fast"]);
  fireEvent.click(button("Yangilash"));
  expect(invoke).toHaveBeenCalledWith("view_refresh", { agentPk: "a1" });
  fireEvent.click(button("Aniq"));
  await waitFor(() => expect(button("Yangilash")).toBeEnabled());
  expect(opened().map((o) => o.preset)).toEqual(["fast", "sharp"]);
  // The end of the first stream is not news any more.
  act(() => opened()[0]!.ended.onmessage("view_lost"));
  expect(screen.queryByRole("alert")).toBeNull();

  fireEvent.click(button("Qulflash"));
  fireEvent.click(screen.getAllByRole("button", { name: "Qulflash" }).at(-1)!);
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("lock_set", {
      targets: ["a1"],
      on: true,
      text: "Diqqat, o'qituvchini tinglang.",
    }),
  );
});

test("an ended or refused stream can be opened again", async () => {
  refuse = "view_busy";
  render(<ViewPage agentPk="a1" />);
  expect(await screen.findByText(/boshqa oynada/)).toBeInTheDocument();
  refuse = undefined;
  fireEvent.click(button("Qayta ulanish"));
  await waitFor(() => expect(button("Yangilash")).toBeEnabled());
  act(() => opened()[1]!.ended.onmessage("no_lesson"));
  expect(screen.getByRole("alert")).toHaveTextContent("Dars boshlanmagan.");
});

test("over the internet the economical preset comes first", async () => {
  vi.mocked(invoke).mockImplementation((command) =>
    Promise.resolve(
      command === "settings_get"
        ? { lang: "uz-Latn", my_name: "U", demo_mbps: null, net_mbps: null }
        : command === "room_state" ? snapshot({ lesson, pcs: [pc({ path: "net" })] }) : [],
    ),
  );
  render(<ViewPage agentPk="a1" />);
  await waitFor(() => expect(button("Yangilash")).toBeEnabled());
  expect(opened().map((o) => o.preset)).toEqual(["economy"]);
  expect(button("Tejamkor")).toHaveAttribute("aria-pressed", "true");
});
