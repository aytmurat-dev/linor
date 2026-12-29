import { createContext, use, useEffect, useId, useRef, useState, type ReactNode } from "react";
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

interface ModalProps {
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
}

/** Where a `Modal` stands: over the window, or beside the button that opened it. */
export const ModalPlace = createContext<"window" | "beside">("window");

/** `onClose` is called for Escape as well. */
export function Modal(props: ModalProps) {
  return use(ModalPlace) === "beside" ? <Beside {...props} /> : <Dialog {...props} />;
}

const FOOTER = "flex flex-wrap gap-2";

/** The page behind stays in use: a click there or Escape closes this. */
function Beside({ title, onClose, children, footer }: ModalProps) {
  const panel = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const [before] = useState(() => document.activeElement);
  useEffect(() => {
    const box = panel.current;
    if (!box?.contains(document.activeElement)) box?.focus();
    return () => {
      // Whoever clicked elsewhere stays there.
      const now = document.activeElement;
      if (before instanceof HTMLElement && (now === null || now === document.body)) before.focus();
    };
  }, [before]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" && open.length === 0) onClose();
    };
    const down = (e: PointerEvent) => {
      const at = e.target;
      // The button beside opens and closes by itself; a dialog above is not "elsewhere".
      if (at instanceof Element && !panel.current?.parentElement?.contains(at) && open.length === 0 && !at.closest("[data-toasts]"))
        onClose();
    };
    document.addEventListener("keydown", key);
    document.addEventListener("pointerdown", down);
    return () => {
      document.removeEventListener("keydown", key);
      document.removeEventListener("pointerdown", down);
    };
  }, [onClose]);
  return (
    <div
      ref={panel}
      role="dialog"
      aria-labelledby={titleId}
      tabIndex={-1}
      className="flex max-h-[min(34rem,70vh)] w-[min(26rem,calc(100vw-3rem))] animate-pop flex-col rounded-md border-[1.5px] border-ink bg-white text-ink shadow-pop outline-none"
    >
      <h2 id={titleId} className="px-5 pt-4 text-lg leading-tight font-extrabold">
        {title}
      </h2>
      <div className="min-h-0 overflow-y-auto px-5 py-3">{children}</div>
      {footer !== undefined && <div className={`px-5 pb-5 ${FOOTER}`}>{footer}</div>}
    </div>
  );
}

function Dialog({ title, onClose, children, footer }: ModalProps) {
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
      className="fixed inset-0 z-40 flex items-center justify-center bg-ink/50 p-6 max-lg:p-3"
    >
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        className="flex max-h-full w-full max-w-lg animate-pop flex-col rounded-md bg-white shadow-pop outline-none"
      >
        <h2 id={titleId} className="px-6 pt-6 text-[1.375rem] leading-tight font-extrabold">
          {title}
        </h2>
        <div className="overflow-y-auto px-6 py-4">{children}</div>
        {footer !== undefined && <div className={`px-6 pb-6 ${FOOTER}`}>{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}
