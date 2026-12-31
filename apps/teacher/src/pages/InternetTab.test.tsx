import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { useStore } from "../store";
import { InternetTab } from "./InternetTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

const room = { room_id: "r1", name: "9-xona", on: false, total: 12, synced: 0 };
let info = { relay_url: "", rooms: [room] };
let unreachable = false;

beforeEach(() => {
  info = { relay_url: "", rooms: [room] };
  unreachable = false;
  useStore.setState({ notice: null });
  vi.mocked(invoke).mockReset().mockImplementation((command) => {
    if (command === "internet_check" && unreachable) {
      return Promise.reject({ code: "relay_unreachable", params: {} });
    }
    if (command === "internet_save") info = { ...info, relay_url: "https://r.uz" };
    if (command === "internet_set") {
      info = { ...info, rooms: [{ ...room, on: true, synced: 5 }] };
    }
    return Promise.resolve(command === "internet_info" ? info : null);
  });
});
const button = (name: string) => screen.getByRole("button", { name });

test("the address first, then the rooms", async () => {
  render(<InternetTab />);
  const field = await screen.findByLabelText(/Linor Relay manzili/);
  const choice = () => screen.getByRole("checkbox", { name: "9-xona" });
  expect(choice()).toBeDisabled();
  expect(button("Tekshirish")).toBeDisabled();
  fireEvent.change(field, { target: { value: "https://r.uz" } });
  fireEvent.click(button("Saqlash"));
  await waitFor(() => expect(choice()).toBeEnabled());
  expect(invoke).toHaveBeenCalledWith("internet_save", { url: "https://r.uz" });
  fireEvent.click(choice());
  expect(await screen.findByText("5 / 12 yangilandi")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("internet_set", { roomId: "r1", on: true });
  expect(choice()).toBeChecked();
  expect(screen.getByText(/xona paketini qayta saqlang/)).toBeInTheDocument();
});

test("checks the relay", async () => {
  render(<InternetTab />);
  const field = await screen.findByLabelText(/Linor Relay manzili/);
  fireEvent.change(field, { target: { value: "https://x.uz" } });
  fireEvent.click(button("Tekshirish"));
  expect(await screen.findByText("Server javob berdi")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("internet_check", { url: "https://x.uz" });
  unreachable = true;
  await waitFor(() => expect(button("Tekshirish")).toBeEnabled());
  fireEvent.click(button("Tekshirish"));
  await waitFor(() => expect(screen.queryByText("Server javob berdi")).toBeNull());
  expect(screen.getByRole("status")).not.toBeEmptyDOMElement();
  // The answer stands at the field and nowhere else.
  expect(useStore.getState().notice).toBeNull();
});
