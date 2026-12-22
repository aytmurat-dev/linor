import { useEffect, useId, useRef, type ReactNode } from "react";

/** Modal dialog. `onClose` is called for Escape as well. */
export function Modal({ title, onClose, children, footer }: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
}) {
  const panel = useRef<HTMLDivElement>(null);
  const titleId = useId();

  useEffect(() => {
    const before = document.activeElement;
    if (!panel.current?.contains(before)) panel.current?.focus();
    return () => {
      if (before instanceof HTMLElement) before.focus();
    };
  }, []);

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/45 p-6">
      <div
        ref={panel}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            onClose();
          }
        }}
        className="flex max-h-full w-full max-w-lg flex-col rounded-lg bg-white shadow-xl outline-none"
      >
        <h2 id={titleId} className="px-5 pt-4 text-lg font-semibold">
          {title}
        </h2>
        <div className="overflow-y-auto px-5 py-3">{children}</div>
        {footer !== undefined && <div className="flex justify-end gap-2 px-5 pb-4">{footer}</div>}
      </div>
    </div>
  );
}
