import { useCallback, useLayoutEffect, useRef, useState } from "react";

export interface MenuItem {
  text: string;
  disabled?: boolean;
  onClick: () => void;
}

/** Menu at a point of the window; closes on Escape or a click outside. */
export function Menu({ x, y, items, onClose }: {
  x: number;
  y: number;
  items: MenuItem[];
  onClose: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ left: x, top: y });
  const [before] = useState(() => document.activeElement);
  const back = useCallback(() => {
    if (before instanceof HTMLElement) before.focus();
  }, [before]);

  // In the layout phase: a dialog that opens now takes the focus after this.
  useLayoutEffect(() => back, [back]);

  useLayoutEffect(() => {
    const rect = box.current?.getBoundingClientRect();
    if (rect) {
      setAt({
        left: Math.max(4, Math.min(x, window.innerWidth - rect.width - 4)),
        top: Math.max(4, Math.min(y, window.innerHeight - rect.height - 4)),
      });
    }
    box.current?.querySelector<HTMLButtonElement>("button:enabled")?.focus();
  }, [x, y]);

  const move = (step: number) => {
    const buttons = [...(box.current?.querySelectorAll<HTMLButtonElement>("button:enabled") ?? [])];
    const now = buttons.findIndex((b) => b === document.activeElement);
    buttons[(now + step + buttons.length) % buttons.length]?.focus();
  };

  return (
    <div
      className="fixed inset-0 z-30"
      onClick={(e) => {
        e.stopPropagation();
        onClose();
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        onClose();
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape" || e.key === "Tab") {
          e.preventDefault();
          onClose();
        }
        if (e.key === "ArrowDown") move(1);
        if (e.key === "ArrowUp") move(-1);
      }}
    >
      <div
        ref={box}
        role="menu"
        style={at}
        className="fixed min-w-48 rounded-md border border-line bg-white py-1 shadow-lg"
      >
        {items.map((item) => (
          <button
            key={item.text}
            type="button"
            role="menuitem"
            disabled={item.disabled}
            onClick={() => {
              // A dialog gives the focus back to what had it when it opened.
              back();
              item.onClick();
            }}
            className="block w-full px-3 py-1.5 text-left hover:bg-ground focus-visible:bg-ground disabled:opacity-45"
          >
            {item.text}
          </button>
        ))}
      </div>
    </div>
  );
}
