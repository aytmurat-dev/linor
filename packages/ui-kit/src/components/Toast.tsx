import { useEffect } from "react";
import { createPortal } from "react-dom";
import { t } from "../i18n";
import { Icon } from "./Icon";

const SHOW_MS = 5_000;

export interface ToastItem {
  id: number;
  text: string;
  kind: "info" | "error";
}

/** Short message. An error stays until somebody closes it. */
function Toast({ item, onDone }: { item: ToastItem; onDone: (id: number) => void }) {
  const { id, text, kind } = item;
  const error = kind === "error";
  useEffect(() => {
    if (error) return;
    const timer = setTimeout(() => onDone(id), SHOW_MS);
    return () => clearTimeout(timer);
  }, [error, id, onDone]);

  return (
    <div
      role={error ? "alert" : "status"}
      className={`dark flex max-h-60 animate-pop items-start gap-3 overflow-y-auto rounded-md px-4 py-3 font-semibold text-white shadow-pop ${error ? "bg-danger" : "bg-accent"}`}
    >
      <Icon name={error ? "warn" : "check"} className="mt-px size-5" />
      <span className="min-w-0 break-words">{text}</span>
      {error && (
        <button type="button" aria-label={t("common.close")} className="rounded-sm p-0.5 hover:bg-white/20" onClick={() => onDone(id)}>
          <Icon name="x" />
        </button>
      )}
    </div>
  );
}

/** Messages at the bottom, also above a dialog. */
export function Toasts({ items, onDone }: { items: ToastItem[]; onDone: (id: number) => void }) {
  return createPortal(
    <div
      data-toasts
      className="fixed bottom-5 left-1/2 z-50 flex w-max max-w-[min(36rem,90vw)] -translate-x-1/2 flex-col items-center gap-2"
    >
      {items.map((item) => (
        <Toast key={item.id} item={item} onDone={onDone} />
      ))}
    </div>,
    document.body,
  );
}
