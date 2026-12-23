import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useStore } from "../store";
import { status } from "../testing";
import { Sidebar } from "./Sidebar";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

test("the version opens the list of licenses", async () => {
  useStore.setState({ status: status({ version: "1.2.3" }) });
  render(<Sidebar />);
  fireEvent.click(screen.getByRole("button", { name: "Versiya 1.2.3" }));
  expect(screen.getByRole("dialog", { name: "Dastur haqida" })).toBeInTheDocument();
  const details = screen.getByText(/litsenziyalari/).closest("details")!;
  details.open = true;
  await act(async () => void fireEvent(details, new Event("toggle")));
  expect(await screen.findByText(/react-dom/)).toBeInTheDocument();
});
