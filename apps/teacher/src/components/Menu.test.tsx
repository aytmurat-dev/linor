import { Modal } from "@linor/ui-kit";
import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { expect, test } from "vitest";
import { Menu } from "./Menu";

function Page() {
  const [menu, setMenu] = useState(false);
  const [dialog, setDialog] = useState(false);
  const item = { text: "Item", onClick: () => setDialog(true) };
  return (
    <>
      <button onClick={() => setMenu(true)}>Opener</button>
      {menu && <Menu x={0} y={0} items={[item]} onClose={() => setMenu(false)} />}
      {dialog && <Modal title="D" onClose={() => setDialog(false)}>d</Modal>}
    </>
  );
}

test("the focus goes back to what opened the menu", () => {
  render(<Page />);
  const opener = screen.getByRole("button", { name: "Opener" });
  for (const key of ["Escape", "Tab"]) {
    opener.focus();
    fireEvent.click(opener);
    expect(screen.getByRole("menuitem")).toHaveFocus();
    fireEvent.keyDown(screen.getByRole("menuitem"), { key });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(opener).toHaveFocus();
  }
  fireEvent.click(opener);
  fireEvent.click(screen.getByRole("menuitem"));
  expect(screen.getByRole("dialog")).toHaveFocus();
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(opener).toHaveFocus();
});
