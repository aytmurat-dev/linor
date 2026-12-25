import { useEffect } from "react";
import { createPortal } from "react-dom";
import { t } from "../i18n";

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
      className={`flex max-h-60 items-start gap-3 overflow-y-auto rounded-md px-4 py-2.5 text-white shadow-lg ${error ? "bg-danger" : "bg-ink"}`}
    >
      <span className="min-w-0 break-words">{text}</span>
      {error && (
        <button type="button" aria-label={t("common.close")} className="px-1" onClick={() => onDone(id)}>
          ×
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
