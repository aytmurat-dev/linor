import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { RoomSnapshot } from "../api";
import { useStore } from "../store";
import { pc, snapshot } from "../testing";
import { RoomStrips } from "./Strips";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0, class: null, asks: null };
const show = (over: Partial<RoomSnapshot>) => {
  useStore.setState({ takenBy: null, micLost: null, snapshot: snapshot({ lesson, pcs: [pc()], ...over }) });
  render(<RoomStrips />);
};
const button = (name: string) => screen.getByRole("button", { name });

beforeEach(() => vi.mocked(invoke).mockReset().mockResolvedValue([]));

test("a room without faults has no strips", () => {
  show({});
  expect(document.body.textContent).toBe("");
});

test("no computer and no relay: the relay is tried again", async () => {
  show({ pcs: [pc({ online: false, connected: false })], relay: false });
  expect(screen.getByRole("alert")).toHaveTextContent("Kompyuterlar ko'rinmayapti, Linor Relay ham javob bermayapti.");
  fireEvent.click(button("Qayta urinish"));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("relay_retry"));
});

test("the computers where the exam holds only in part", () => {
  const exam = { started_ms: 0, ends_ms: 1, ended_ms: null, kept: false, wrong: [], count: 0, violations: [], gaps: [] };
  const pcs = [pc(), pc({ agent_pk: "a2", pc_name: "PC-02", partial: ["mode"] }), pc({ agent_pk: "a3", pc_name: "PC-03", layer_error: "x" })];
  show({ exam, pcs });
  expect(screen.getByRole("alert")).toHaveTextContent("PC-02, PC-03 da imtihon cheklovi ishlamayapti.");
  act(() => useStore.setState({ snapshot: snapshot({ lesson, exam: { ...exam, ended_ms: 1 }, pcs }) }));
  expect(screen.queryByRole("alert")).toBeNull();
});

test("a room that was taken away, and a microphone that broke off", () => {
  show({});
  act(() => useStore.setState({ takenBy: "Rahmonov", micLost: "all" }));
  // It is one's own again.
  expect(screen.getByRole("alert")).toHaveTextContent("Mikrofon uzildi.");
  act(() => useStore.setState({ snapshot: snapshot({ lesson: { ...lesson, mine: false }, pcs: [pc()] }) }));
  expect(screen.getByRole("alert")).toHaveTextContent("Uni administrator egalladi: Rahmonov.");
  expect(button("Xona tanlash")).toBeInTheDocument();
});
