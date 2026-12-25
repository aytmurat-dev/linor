import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { ErrorBoundary, errorText, Modal, setLang, t, TextField, Toasts } from "./index";

test("texts, parameters and unknown error codes", () => {
  setLang("ru");
  expect(document.documentElement.lang).toBe("ru");
  setLang("no-such-language");
  expect(document.documentElement.lang).toBe("uz-Latn");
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

test("only the top dialog is reachable, and errors stay above it", () => {
  vi.useFakeTimers();
  const [first, second, done] = [vi.fn(), vi.fn(), vi.fn()];
  const toasts = [
    { id: 1, text: "bad", kind: "error" as const },
    { id: 2, text: "good", kind: "info" as const },
  ];
  const show = (both: boolean) => (
    <>
      <Modal title="A" onClose={first}>a</Modal>
      {both && <Modal title="B" onClose={second}>b</Modal>}
      <Toasts items={toasts} onDone={done} />
    </>
  );
  const { container, rerender, unmount } = render(show(false));
  rerender(show(true));
  const layer = (title: string) => screen.getByRole("dialog", { name: title }).parentElement!;
  expect(container).toHaveAttribute("inert");
  expect(layer("A")).toHaveAttribute("inert");
  expect(layer("B")).not.toHaveAttribute("inert");
  // The focus is lost after a click beside the panel.
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(second).toHaveBeenCalledOnce();
  expect(first).not.toHaveBeenCalled();
  rerender(show(false));
  expect(layer("A")).not.toHaveAttribute("inert");

  vi.advanceTimersByTime(60_000);
  expect(done).toHaveBeenCalledExactlyOnceWith(2);
  expect(screen.getByRole("alert").closest("[inert]")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: t("common.close") }));
  expect(done).toHaveBeenLastCalledWith(1);
  unmount();
  expect(container).not.toHaveAttribute("inert");
  vi.useRealTimers();
});

test("text field reports its error", () => {
  render(<TextField label="Name" value="" onChange={() => undefined} error="bad" />);
  expect(screen.getByLabelText("Name")).toHaveAccessibleDescription("bad");
});
