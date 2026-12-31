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
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const pin = (value: string) => fireEvent.change(screen.getByLabelText("PIN", { selector: "input" }), { target: { value } });
const enter = () => screen.getByRole("button", { name: "Kirish" });

beforeEach(() => void vi.mocked(invoke).mockReset().mockResolvedValue(undefined));
afterEach(() => void vi.useRealTimers());

test("class, name and PIN; the reason of a refusal", async () => {
  render(<LoginView classes={["5-A", "5-B"]} students={students} hello={null} />);
  expect(screen.getByRole("heading")).toHaveTextContent("Qaysi sinfdansiz?");
  expect(screen.queryByRole("button", { name: "Ali" })).toBeNull();
  press("5-A");
  expect(screen.getByRole("heading")).toHaveTextContent("5-A, kim ishlaydi?");
  expect(screen.queryByRole("button", { name: "Vali" })).not.toBeInTheDocument();
  expect(enter()).toBeDisabled();
  expect(screen.getByRole("button", { name: "7" })).toBeDisabled();
  press("Ali");
  expect(screen.getByLabelText("PIN", { selector: "input" })).toHaveFocus();
  pin("12x3");
  expect(enter()).toBeDisabled();
  // The keys of the window add to what is typed.
  for (const key of ["4", "5", "6", "7"]) press(key);
  expect(screen.getByLabelText("PIN", { selector: "input" })).toHaveValue("123456");
  press("Oxirgi raqamni o'chirish");
  press("Oxirgi raqamni o'chirish");
  vi.mocked(invoke).mockRejectedValueOnce("wrong_pin");
  fireEvent.click(enter());
  expect(await screen.findByText("PIN noto'g'ri. Qayta kiriting.")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("login_try", { studentId: "a", pin: "1234" });
  expect(screen.getByLabelText("PIN", { selector: "input" })).toHaveValue("");
  vi.mocked(invoke).mockRejectedValueOnce("offline");
  pin("1234");
  fireEvent.click(enter());
  expect(await screen.findByText("Kirib bo'lmadi. Qayta urinib ko'ring.")).toBeInTheDocument();
});

test("in a lesson the class is known", () => {
  const { rerender } = render(<LoginView classes={["5-A"]} students={students} hello={null} />);
  expect(screen.getByRole("heading")).toHaveTextContent("5-A, kim ishlaydi?");
  expect(screen.queryByRole("button", { name: "Boshqa sinf" })).toBeNull();
  press("Ali");
  // The lesson is over: the class is asked, and nobody stays chosen.
  rerender(<LoginView classes={["5-A", "5-B"]} students={students} hello={null} />);
  press("5-A");
  press("Ali");
  pin("12");
  press("Boshqa sinf");
  press("5-A");
  expect(screen.getByText("Ismingizni bosing.")).toBeInTheDocument();
});

test("too many wrong PINs: the seconds run and the form comes back", async () => {
  vi.useFakeTimers();
  render(<LoginView classes={["5-A"]} students={students} hello={null} />);
  press("Ali");
  pin("9999");
  vi.mocked(invoke).mockRejectedValueOnce("locked 57");
  await act(() => fireEvent.click(enter()));
  expect(screen.getByRole("timer")).toHaveTextContent("57");
  expect(screen.queryByLabelText("PIN", { selector: "input" })).toBeNull();
  act(() => vi.advanceTimersByTime(56_000));
  expect(screen.getByRole("timer")).toHaveTextContent("1");
  act(() => vi.advanceTimersByTime(1_000));
  expect(enter()).toBeEnabled();
});

test("the window greets by the first name", () => {
  const hello = (name: string) => <LoginView classes={["5-A"]} students={students} hello={name} />;
  const { rerender } = render(hello("Karimova Madina"));
  expect(screen.getByText("Salom, Madina!")).toBeInTheDocument();
  rerender(hello("Madina Karimova"));
  expect(screen.getByText("Salom, Madina!")).toBeInTheDocument();
  rerender(hello("Aliyev"));
  expect(screen.getByText("Salom, Aliyev!")).toBeInTheDocument();
});

test("a student without a PIN", async () => {
  render(<LoginView classes={["5-A", "5-B"]} students={students} hello={null} />);
  press("5-B");
  press("Vali");
  // The window does not tell who has none.
  expect(screen.getByLabelText("PIN", { selector: "input" })).toHaveAccessibleDescription("PIN berilmagan bo'lsa, bo'sh qoldiring.");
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
