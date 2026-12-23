import { Button, t } from "@linor/ui-kit";
import { useEffect } from "react";
import type { Message } from "../api";

export function MessageView({ message, onClose, onOpen }: {
  message: Message;
  onClose: (seq: number) => void;
  onOpen: () => void;
}) {
  const { seq, duration_s } = message;
  useEffect(() => {
    if (duration_s <= 0) return;
    const timer = setTimeout(() => onClose(seq), duration_s * 1000);
    return () => clearTimeout(timer);
  }, [seq, duration_s, onClose]);

  return (
    <main className="flex h-full flex-col gap-3 bg-white p-5">
      <p role="alert" className="min-h-0 flex-1 overflow-y-auto text-lg break-words whitespace-pre-wrap">
        {message.text}
      </p>
      <div className="flex justify-end gap-2">
        {message.open && (
          <Button
            kind="secondary"
            onClick={() => {
              onOpen();
              onClose(seq);
            }}
          >
            {t("file.open")}
          </Button>
        )}
        <Button autoFocus onClick={() => onClose(seq)}>
          {t("common.ok")}
        </Button>
      </div>
    </main>
  );
}
