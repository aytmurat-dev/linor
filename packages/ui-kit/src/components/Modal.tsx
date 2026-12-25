import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

/** Open dialogs; the last one is on top. */
const open: HTMLElement[] = [];

/** Only the top dialog and the messages can be reached, also with the Tab key. */
function fence() {
  const top = open.at(-1);
  for (const child of document.body.children) {
    child.toggleAttribute("inert", top !== undefined && child !== top && !child.hasAttribute("data-toasts"));
  }
}

/** Modal dialog. `onClose` is called for Escape as well. */
export function Modal({ title, onClose, children, footer }: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
}) {
  const layer = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const titleId = useId();
  // Read before a field with `autoFocus` takes it.
  const [before] = useState(() => document.activeElement);

  useEffect(() => {
    const mine = layer.current;
    if (mine === null) return;
    open.push(mine);
    fence();
    if (!panel.current?.contains(document.activeElement)) panel.current?.focus();
    return () => {
      open.splice(open.indexOf(mine), 1);
      fence();
      if (before instanceof HTMLElement) before.focus();
    };
  }, [before]);
  useEffect(() => {
    // On the document: a click beside the panel takes the focus away from it.
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" && open.at(-1) === layer.current) onClose();
    };
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  }, [onClose]);

  return createPortal(
    <div
      ref={layer}
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/45 p-6 max-lg:p-3"
    >
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        className="flex max-h-full w-full max-w-lg flex-col rounded-lg bg-white shadow-xl outline-none"
      >
        <h2 id={titleId} className="px-5 pt-4 text-lg font-semibold">
          {title}
        </h2>
        <div className="overflow-y-auto px-5 py-3">{children}</div>
        {footer !== undefined && <div className="flex justify-end gap-2 px-5 pb-4">{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}
