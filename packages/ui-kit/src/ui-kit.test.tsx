import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { ErrorBoundary, errorText, Modal, setLang, t, TextField } from "./index";

test("texts, parameters and unknown error codes", () => {
  setLang("no-such-language");
  expect(t("app.name")).toBe("Linor");
  expect(t("power.notice", { seconds: 30, action: "x" })).toContain("30");
  expect(errorText("busy")).not.toBe(errorText("internal"));
  expect(errorText("no_such_code")).toBe(errorText("internal"));
});

test("an error while drawing shows a button instead of nothing", () => {
  const log = vi.spyOn(console, "error").mockImplementation(() => undefined);
  const Broken = () => {
    throw new Error("x");
  };
  render(<ErrorBoundary><Broken /></ErrorBoundary>);
  expect(screen.getByRole("button", { name: t("common.reload") })).toBeInTheDocument();
  log.mockRestore();
});

test("modal takes the focus and closes with Escape", () => {
  const onClose = vi.fn();
  render(<Modal title="T" onClose={onClose}>body</Modal>);
  expect(screen.getByRole("dialog", { name: "T" })).toHaveFocus();
  fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
  expect(onClose).toHaveBeenCalledOnce();
});

test("text field reports its error", () => {
  render(<TextField label="Name" value="" onChange={() => undefined} error="bad" />);
  expect(screen.getByLabelText("Name")).toHaveAccessibleDescription("bad");
});
