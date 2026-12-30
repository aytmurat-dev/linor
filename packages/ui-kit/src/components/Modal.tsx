import { createContext, use, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { t } from "../i18n";
import { IconButton } from "./Button";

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
  return use(ModalPlace) === "beside" ? <Pop {...props} /> : <Dialog {...props} />;
}

const FOOTER = "flex flex-wrap gap-2";

/**
 * A sheet beside the button that opened it; the element around both is its place, or a farther
 * one with `data-pops`. The page behind
 * stays in use: a click there or Escape closes this.
 */
export function Pop({ title, onClose, children, footer, className = "w-[min(21.25rem,calc(100vw-3rem))]" }: ModalProps & {
  className?: string;
}) {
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
      const around = panel.current?.closest("[data-pops]") ?? panel.current?.parentElement;
      // The button beside opens and closes by itself; a dialog above is not "elsewhere".
      if (at instanceof Element && !around?.contains(at) && open.length === 0 && !at.closest("[data-toasts]"))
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
      className={`flex max-h-[min(34rem,70vh)] animate-pop cursor-default flex-col rounded-md bg-white text-left text-base font-normal text-ink shadow-pop outline-none ${className}`}
    >
      <div className="flex items-start gap-2 pt-3 pr-2 pl-4.5">
        <h2 id={titleId} className="min-w-0 flex-1 pt-1.5 text-xl leading-tight font-extrabold break-words">
          {title}
        </h2>
        <IconButton icon="x" label={t("common.close")} onClick={onClose} className="size-9!" />
      </div>
      <div className="min-h-0 overflow-y-auto px-4.5 pt-2 pb-4.5">{children}</div>
      {footer !== undefined && <div className={`px-4.5 pb-4.5 ${FOOTER}`}>{footer}</div>}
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
