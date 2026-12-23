import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { status } from "../testing";
import { PasswordModal } from "./PasswordModal";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve()) }));
const { invoke } = await import("@tauri-apps/api/core");

test("a deputy administrator chooses the password first", async () => {
  useStore.setState({ status: status({ access: "deputy", needs_password: true }) });
  const done = vi.fn();
  render(<PasswordModal onUnlocked={done} onClose={vi.fn()} />);
  const open = screen.getByRole("button", { name: "Ochish" });
  fireEvent.change(screen.getByLabelText("Boshqaruv paroli"), { target: { value: "password1" } });
  expect(open).toBeDisabled();
  fireEvent.change(screen.getByLabelText("Parolni takrorlang"), { target: { value: "password1" } });
  fireEvent.click(open);
  await waitFor(() => expect(done).toHaveBeenCalled());
  expect(invoke).toHaveBeenCalledWith("admin_set_password", { password: "password1" });
  expect(useStore.getState().status?.needs_password).toBe(false);
});
