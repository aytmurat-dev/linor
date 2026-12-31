import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { auditDetail, AuditTab } from "./AuditTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

test("people see who looked at what", async () => {
  const key = "0".repeat(64);
  const rows = [
    { id: 3, ts_ms: 0, who: "Karimov", action: "policy_publish", target: key, detail: "7" },
    { id: 2, ts_ms: 0, who: "Aliyeva", action: "logs_view", target: "PC-01", detail: '{"report":"blocked","from_ms":0,"to_ms":null}' },
    { id: 1, ts_ms: 0, who: null, action: "something_new", target: null, detail: null },
  ];
  const page = Array.from({ length: 47 }, (_, i) => ({ ...rows[2], id: -i }));
  vi.mocked(invoke).mockResolvedValue({ rows: [...rows, ...page], people: ["Aliyeva", "Karimov"], actions: ["logs_view"] });
  render(<AuditTab />);
  expect(await screen.findByRole("cell", { name: "Tarix ko'rildi" })).toBeInTheDocument();
  expect(screen.getByText(/^PC-01, Taqiqlangan urinishlar, /)).toBeInTheDocument();
  expect(screen.getAllByText("something_new")).toHaveLength(48);
  // A key says nothing to a person.
  expect(screen.getByText("7-nashr")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledExactlyOnceWith("audit_list", { filter: expect.objectContaining({ who: null, before: null }) });
  fireEvent.click(screen.getByRole("button", { name: "Eskiroq" }));
  await waitFor(() => expect(invoke).toHaveBeenLastCalledWith("audit_list", { filter: expect.objectContaining({ before: -46 }) }));
  // Another question starts from the newest row.
  fireEvent.change(screen.getByLabelText("Kim"), { target: { value: "Karimov" } });
  expect(invoke).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByRole("button", { name: "Ko'rsatish" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenLastCalledWith("audit_list", { filter: expect.objectContaining({ who: "Karimov", before: null }) }),
  );
  expect(auditDetail("PC-02")).toBe("PC-02");
  expect(auditDetail("12")).toBe("12");
  expect(auditDetail('{"present":false}')).toBe("yo'q");
});
