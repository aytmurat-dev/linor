import { Button, Icon, t } from "@linor/ui-kit";
import { useEffect } from "react";
import type { Message } from "../api";
import { useLeft } from "../left";

const BARS = 10;

/** The words of the teacher. */
export function MessageView({ message, onClose }: {
  message: Message;
  onClose: (seq: number) => void;
}) {
  const { seq, duration_s } = message;
  const left = useLeft(seq, duration_s);
  useEffect(() => {
    if (left === 0) onClose(seq);
  }, [left, seq, onClose]);

  return (
    <main className="flex h-full flex-col gap-3 bg-white p-6">
      <h1 className="flex items-center gap-2 font-bold text-muted">
        <Icon name="message" />
        {t("msg.title")}
      </h1>
      <p role="alert" className="min-h-0 flex-1 overflow-y-auto text-2xl leading-tight font-bold break-words whitespace-pre-wrap">
        {message.text}
      </p>
      {left !== null && (
        <div>
          <div aria-hidden className="flex gap-1">
            {Array.from({ length: BARS }, (_, i) => (
              <span key={i} className={`h-3 flex-1 ${i * duration_s < left * BARS ? "bg-ink" : "bg-line"}`} />
            ))}
          </div>
          <p className="mt-2 text-sm text-muted">{t("msg.closes_in", { seconds: left })}</p>
        </div>
      )}
      <div className="flex items-center gap-4">
        <span className="min-w-0 flex-1 truncate text-sm text-muted">{message.teacher}</span>
        <Button autoFocus className="min-h-12 px-6!" onClick={() => onClose(seq)}>
          {t("common.close")}
        </Button>
      </div>
    </main>
  );
}
