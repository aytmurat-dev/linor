import { render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { auditDetail, AuditTab } from "./AuditTab";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const { invoke } = await import("@tauri-apps/api/core");

test("people see who looked at what", async () => {
  vi.mocked(invoke).mockResolvedValue([
    { id: 2, ts_ms: 0, action: "logs_view", target: "PC-01", detail: '{"report":"blocked","from_ms":0,"to_ms":null}' },
    { id: 1, ts_ms: 0, action: "something_new", target: null, detail: null },
  ]);
  render(<AuditTab />);
  expect(await screen.findByText("Jurnal yoki hisobot ko'rildi")).toBeInTheDocument();
  expect(screen.getByText(/^Bloklangan urinishlar, /)).toBeInTheDocument();
  expect(screen.getByText("something_new")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledExactlyOnceWith("audit_list", { before: null });
  expect(auditDetail("PC-02")).toBe("PC-02");
  expect(auditDetail("12")).toBe("12");
  expect(auditDetail('{"present":false}')).toBe("yo'q");
});
