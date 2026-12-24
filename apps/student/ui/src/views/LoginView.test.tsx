import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { AssignView } from "./AssignView";
import { LoginView } from "./LoginView";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const students = [
  { id: "a", name: "Ali", class: "5-A" },
  { id: "v", name: "Vali", class: "5-B" },
];
const choose = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
const enter = () => screen.getByRole("button", { name: "Kirish" });

beforeEach(() => void vi.mocked(invoke).mockReset().mockResolvedValue(undefined));
afterEach(() => void vi.useRealTimers());

test("class, name and PIN; the reason of a refusal", async () => {
  render(<LoginView classes={["5-A", "5-B"]} students={students} />);
  expect(screen.getByLabelText("Ism")).toBeDisabled();
  choose("Sinf", "5-A");
  expect(screen.queryByRole("option", { name: "Vali" })).not.toBeInTheDocument();
  choose("Ism", "a");
  choose("PIN", "12x3");
  expect(enter()).toBeDisabled();
  choose("PIN", "1234");
  vi.mocked(invoke).mockRejectedValueOnce("wrong_pin");
  fireEvent.click(enter());
  expect(await screen.findByText("PIN noto'g'ri.")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("login_try", { studentId: "a", pin: "1234" });
  expect(screen.getByLabelText("PIN")).toHaveValue("");
  vi.mocked(invoke).mockRejectedValueOnce("offline");
  choose("PIN", "1234");
  fireEvent.click(enter());
  expect(await screen.findByText("Kirib bo'lmadi. Qayta urinib ko'ring.")).toBeInTheDocument();
});

test("a student without a PIN", async () => {
  render(<LoginView classes={["5-A", "5-B"]} students={students} />);
  choose("Sinf", "5-B");
  choose("Ism", "v");
  // The window does not tell who has none.
  expect(screen.getByLabelText("PIN")).toHaveAccessibleDescription("PIN berilmagan bo'lsa, bo'sh qoldiring.");
  vi.mocked(invoke).mockRejectedValueOnce("need_pin");
  await act(() => fireEvent.click(enter()));
  expect(screen.getByText("PIN kiriting.")).toBeInTheDocument();
  await act(() => fireEvent.click(enter()));
  expect(invoke).toHaveBeenCalledWith("login_try", { studentId: "v", pin: "" });
});

test("silence for thirty seconds means yes", () => {
  vi.useFakeTimers();
  render(<AssignView name="Ali" />);
  expect(screen.getByText("Siz Alimisiz?")).toBeInTheDocument();
  act(() => vi.advanceTimersByTime(29_999));
  expect(invoke).not.toHaveBeenCalled();
  act(() => vi.advanceTimersByTime(1));
  expect(invoke).toHaveBeenCalledExactlyOnceWith("login_confirm", { ok: true });
  fireEvent.click(screen.getByRole("button", { name: "Yo'q" }));
  expect(invoke).toHaveBeenLastCalledWith("login_confirm", { ok: false });
});
