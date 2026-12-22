import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import * as api from "../api";
import { agent } from "../testing";
import { ApproveAllModal, DuplicateModal } from "./ApproveModals";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
beforeEach(() => vi.mocked(invoke).mockReset());

const approve = () => screen.getByRole("button", { name: "Tasdiqlash" });
const type = (label: RegExp, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });

test("a repeated code needs the end of the long code", async () => {
  const onApproved = vi.fn();
  render(
    <DuplicateModal
      agent={agent({ code_duplicate: true })}
      name="PC-01"
      onApproved={onApproved}
      onClose={vi.fn()}
    />,
  );
  expect(screen.getByText(/oldiga boring/)).toBeInTheDocument();
  expect(approve()).toBeDisabled();
  type(/oxirgi 8/, "abcd-123");
  expect(approve()).toBeDisabled();

  type(/oxirgi 8/, "abcd-1234");
  vi.mocked(invoke).mockRejectedValueOnce({ code: "code_mismatch", params: {} });
  fireEvent.click(approve());
  expect(await screen.findByText(/boshqa qurilmaniki/)).toBeInTheDocument();
  expect(onApproved).not.toHaveBeenCalled();

  type(/oxirgi 8/, "ffff0000");
  vi.mocked(invoke).mockResolvedValueOnce(undefined);
  fireEvent.click(approve());
  await waitFor(() => expect(onApproved).toHaveBeenCalled());
  expect(invoke).toHaveBeenLastCalledWith("agent_approve", {
    agentPk: "a1",
    pcName: "PC-01",
    codeTail: "ffff0000",
  });
});

test("a foreign row can be taken out of the list", () => {
  const onApprove = vi.fn();
  const agents: api.AgentInfo[] = [agent(), agent({ agent_pk: "a2", pc_name: "NOTEBOOK" })];
  render(<ApproveAllModal agents={agents} onApprove={onApprove} onClose={vi.fn()} />);
  expect(screen.getByRole("dialog", { name: /: 2$/ })).toBeInTheDocument();
  fireEvent.click(screen.getAllByRole("button", { name: "Ro'yxatdan chiqarish" })[1]!);
  type(/Nom boshi/, "INF");
  fireEvent.click(screen.getByRole("button", { name: "Hammasini tasdiqlash" }));
  expect(onApprove).toHaveBeenCalledWith(["a1"], "INF");
});
