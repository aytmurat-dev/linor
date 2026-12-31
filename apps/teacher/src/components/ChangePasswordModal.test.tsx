import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { status } from "../testing";
import { ChangePasswordModal } from "./ChangePasswordModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

test("an easy password is refused at its own field", async () => {
  useStore.setState({ status: status() });
  const onClose = vi.fn();
  render(<ChangePasswordModal onClose={onClose} />);
  const type = (label: string, value: string) =>
    fireEvent.change(screen.getByLabelText(label), { target: { value } });
  const save = screen.getByRole("button", { name: "Almashtirish" });
  type("Hozirgi parol", "eski-parol");
  type("Yangi parol", "12345678");
  expect(save).toBeDisabled();
  type("Yangi parolni takrorlang", "12345678");
  vi.mocked(invoke).mockRejectedValueOnce({ code: "easy_password", params: {} });
  fireEvent.click(save);
  expect(await screen.findByText(/juda oson/)).toBeVisible();
  vi.mocked(invoke).mockResolvedValue(undefined);
  fireEvent.click(save);
  await waitFor(() => expect(onClose).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("admin_change_password", { old: "eski-parol", new: "12345678" });
});
