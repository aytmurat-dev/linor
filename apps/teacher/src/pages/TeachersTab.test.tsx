import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import type { IssueArgs, PermitInfo } from "../api";
import { useStore } from "../store";
import { status } from "../testing";
import { AdminPage } from "./AdminPage";
import { dayStart } from "./JournalPage";
import { TeachersTab } from "./TeachersTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), open: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
const { open, save } = await import("@tauri-apps/plugin-dialog");

const permit = (over: Partial<PermitInfo>): PermitInfo => ({
  serial: "s1",
  name: "Karim",
  code: "0a1b2c3d",
  admin: false,
  rooms: ["10-xona"],
  net: true,
  not_before_ms: 0,
  not_after_ms: 1,
  state: "active",
  mine: false,
  ...over,
});
const button = (name: string) => screen.getByRole("button", { name });
let permits: PermitInfo[];
let waiting: string[];

beforeEach(() => {
  waiting = [];
  permits = [permit({ serial: "s0", name: "Ustoz", mine: true, rooms: null }), permit({})];
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation((name) => {
    if (name === "permit_list") return Promise.resolve(permits);
    if (name === "permit_candidate")
      return Promise.resolve({ teacher_pk: "ff", admin_pk: "aa", name: "Lola", code: "ffeeddcc", known: true });
    if (name === "revocations_waiting") return Promise.resolve(waiting);
    return Promise.resolve(undefined);
  });
  useStore.setState({
    rooms: [
      { room_id: "r1", name: "10-xona", active: 0, classes: [], online: 0, busy: null },
      { room_id: "r2", name: "11-xona", active: 0, classes: [], online: 0, busy: null },
    ],
  });
});

test("a permit for a new teacher", async () => {
  render(<TeachersTab />);
  expect(await screen.findByRole("row", { name: /^Ustoz \(siz\).*Hamma xonalar/ })).toBeVisible();
  vi.mocked(open).mockResolvedValueOnce("C:\\a.lnrteacher");
  fireEvent.click(button("O'qituvchi qo'shish"));
  const dialog = await screen.findByRole("dialog");
  expect(dialog).toHaveTextContent("ffeeddcc");
  expect(button("Ruxsatnomani saqlash")).toBeDisabled();
  fireEvent.click(within(dialog).getByLabelText("11-xona"));
  expect(button("Ruxsatnomani saqlash")).toBeEnabled();
  const from = within(dialog).getByLabelText("Boshlanishi");
  const day = (from as HTMLInputElement).value;
  fireEvent.change(from, { target: { value: "2999-01-01" } });
  expect(button("Ruxsatnomani saqlash")).toBeDisabled();
  fireEvent.change(from, { target: { value: day } });

  // The dialog of the file was cancelled: nothing is lost.
  vi.mocked(save).mockResolvedValueOnce(null);
  fireEvent.click(button("Ruxsatnomani saqlash"));
  await waitFor(() => expect(save).toHaveBeenCalledTimes(1));
  expect(screen.getByRole("dialog")).toBeVisible();
  vi.mocked(save).mockResolvedValueOnce("C:\\a.lnrpermit");
  fireEvent.click(button("Ruxsatnomani saqlash"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  const call = vi.mocked(invoke).mock.calls.find(([name]) => name === "permit_issue");
  const { args, path } = call![1] as { args: IssueArgs; path: string };
  expect(path).toBe("C:\\a.lnrpermit");
  expect(args).toMatchObject({ teacher_pk: "ff", admin_pk: "aa", name: "Lola", rooms: ["r2"], admin: false });
  expect(args.not_before_ms).toBe(dayStart(day));
  expect(args.not_after_ms).toBeGreaterThan(Date.now() + 364 * 86_400_000);
});

test("only the permits of others are extended", async () => {
  permits.push(permit({ serial: "s2", name: "Vali", state: "revoked" }));
  render(<TeachersTab />);
  await screen.findByRole("row", { name: /^Karim/ });
  vi.mocked(save).mockResolvedValueOnce("C:\\k.lnrpermit");
  fireEvent.click(button("Uzaytirish"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("permit_extend", { serial: "s1", path: "C:\\k.lnrpermit" }),
  );
});

test("a permit is revoked", async () => {
  render(<TeachersTab />);
  await screen.findByRole("row", { name: /^Karim/ });
  fireEvent.click(button("Ruxsatnomani bekor qilish"));
  waiting = ["PC-02"];
  permits[1] = permit({ state: "revoked" });
  fireEvent.click(button("Ha, bekor qilinsin"));
  expect(await screen.findByRole("note")).toHaveTextContent("PC-02");
  expect(invoke).toHaveBeenCalledWith("permit_revoke", { serial: "s1" });
  expect(screen.queryByRole("button", { name: "Ruxsatnomani bekor qilish" })).toBeNull();

  fireEvent.click(button("O'z ruxsatnomamni qayta chiqarish"));
  const dialog = screen.getByRole("dialog");
  fireEvent.click(within(dialog).getByRole("button", { name: "O'z ruxsatnomamni qayta chiqarish" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("permit_renew_mine"));
});

test("a deputy administrator has five tabs", () => {
  useStore.setState({ rooms: [], status: status({ access: "deputy" }) });
  render(<AdminPage />);
  expect(screen.getAllByRole("tab").map((tab) => tab.textContent)).toEqual([
    "Kompyuterlar",
    "Xona siyosati",
    "Muzlatish",
    "Yangilash",
    "Amallar tarixi",
  ]);
});
