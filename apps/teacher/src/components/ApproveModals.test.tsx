import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import * as api from "../api";
import { agent } from "../testing";
import { ApprovePage, DuplicateModal } from "./ApproveModals";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");
beforeEach(() => vi.mocked(invoke).mockReset());

const approve = () => screen.getByRole("button", { name: "Tasdiqlash" });
const type = (label: RegExp | string, value: string) =>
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
  type("Oxirgi 8 belgi", "abcd-123");
  expect(approve()).toBeDisabled();

  type("Oxirgi 8 belgi", "abcd-1234");
  vi.mocked(invoke).mockRejectedValueOnce({ code: "code_mismatch", params: {} });
  fireEvent.click(approve());
  expect(await screen.findByText(/boshqa qurilmaniki/)).toBeInTheDocument();
  expect(onApproved).not.toHaveBeenCalled();

  type("Oxirgi 8 belgi", "ffff0000");
  vi.mocked(invoke).mockResolvedValueOnce(undefined);
  fireEvent.click(approve());
  await waitFor(() => expect(onApproved).toHaveBeenCalled());
  expect(invoke).toHaveBeenLastCalledWith("agent_approve", {
    agentPk: "a1",
    pcName: "PC-01",
    codeTail: "ffff0000",
  });
});

test("a foreign row can be taken out of the list, and a repeated code is checked alone", () => {
  const onApprove = vi.fn();
  const onDuplicate = vi.fn();
  const agents: api.AgentInfo[] = [
    agent(),
    agent({ agent_pk: "a2", pc_name: "NOTEBOOK" }),
    agent({ agent_pk: "a3", pc_name: "TWIN", last_ip: "10.0.0.9", code_duplicate: true }),
    agent({ agent_pk: "a4", pc_name: "INF-01", state: "active" }),
  ];
  render(<ApprovePage agents={agents} onApprove={onApprove} onDuplicate={onDuplicate} onClose={vi.fn()} />);
  expect(screen.getByRole("heading", { name: /: 2$/ })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("checkbox", { name: "NOTEBOOK" }));
  expect(screen.getByRole("heading", { name: /: 1$/ })).toBeInTheDocument();
  type(/Nom boshi/, "INF");
  // The first name of the room is taken.
  expect(screen.getByText("INF-02")).toBeInTheDocument();
  expect(screen.getByRole("checkbox", { name: "TWIN" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: /10\.0\.0\.9/ }));
  expect(onDuplicate).toHaveBeenCalledWith(agents[2], "INF-02");
  fireEvent.click(screen.getByRole("button", { name: /^1 ta.*tasdiqlash|^Tasdiqlash.*1/ }));
  expect(onApprove).toHaveBeenCalledWith(["a1"], "INF");
});
