import { t } from "@linor/ui-kit";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { tryLogin } from "../api";
import { LoginView } from "./LoginView";

vi.mock("../api", () => ({ tryLogin: vi.fn() }));

beforeEach(() => void vi.mocked(tryLogin).mockReset());

const student = (id: string, cls: string, has_pin = true) => ({
  id,
  name: `Ism ${id}`,
  class: cls,
  has_pin,
});
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

test("class, name and PIN", async () => {
  vi.mocked(tryLogin).mockRejectedValueOnce("wrong_pin").mockResolvedValueOnce();
  const students = [student("1", "9A"), student("2", "9B")];
  render(<LoginView list={{ classes: ["9A", "9B"], students }} />);
  press("9B");
  expect(screen.queryByText("Ism 1")).toBeNull();
  press("Ism 2");
  const pin = screen.getByLabelText(t("login.pin"));
  expect(screen.getByRole("button", { name: t("login.enter") })).toBeDisabled();
  fireEvent.change(pin, { target: { value: "1111" } });
  press(t("login.enter"));
  expect(await screen.findByText(t("login.wrong_pin"))).toBeInTheDocument();
  expect(pin).toHaveValue("");
  fireEvent.change(pin, { target: { value: "2222" } });
  press(t("login.enter"));
  await waitFor(() => expect(tryLogin).toHaveBeenLastCalledWith("2", "2222"));
  expect(screen.queryByRole("alert")).toBeNull();
});

test("one class is chosen by itself; a student without a PIN enters at once", async () => {
  vi.mocked(tryLogin).mockRejectedValueOnce("internal");
  render(<LoginView list={{ classes: ["9A"], students: [student("1", "9A", false)] }} />);
  expect(screen.queryByRole("button", { name: t("common.back") })).toBeNull();
  press("Ism 1");
  expect(screen.queryByLabelText(t("login.pin"))).toBeNull();
  press(t("login.enter"));
  expect(await screen.findByText(t("login.failed"))).toBeInTheDocument();
  expect(tryLogin).toHaveBeenCalledExactlyOnceWith("1", "");
  press(t("common.back"));
  expect(screen.getByRole("button", { name: "Ism 1" })).toBeInTheDocument();
});
