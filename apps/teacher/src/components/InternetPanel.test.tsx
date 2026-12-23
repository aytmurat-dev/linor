import type { Layer } from "@linor/proto";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { ActionResult, BlockedInfo, RoomSnapshot } from "../api";
import { pc, snapshot } from "../testing";
import { InternetPanel } from "./InternetPanel";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const lesson = { lesson_id: "l", mine: true, owner_name: null, started_ms: 0 };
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
const show = (over: Partial<RoomSnapshot>) =>
  render(<InternetPanel snapshot={snapshot({ lesson, ...over })} act={act} />);
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const called = (change: object) =>
  waitFor(() => expect(invoke).toHaveBeenCalledWith("layer_set", { change }));

beforeEach(() => vi.mocked(invoke).mockReset().mockResolvedValue([]));

test("sites are added and removed", async () => {
  show({ layer: { layer: layer({ block: ["b.uz"] }), template_id: null } });
  fireEvent.change(screen.getByLabelText("Saytni bloklash"), { target: { value: "a.uz" } });
  fireEvent.click(button("Bloklash"));
  await called({ t: "add", list: "block", text: "a.uz" });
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
    rights: { may_allow: "none", may_allowlist: false },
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
  expect(screen.getByText("Qat'iy bloklangan toifa: games")).toBeInTheDocument();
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
