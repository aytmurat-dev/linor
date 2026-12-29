import { Button, Icon, t } from "@linor/ui-kit";
import { useEffect } from "react";
import { openFolder, type Message } from "../api";

export function MessageView({ message, onClose }: {
  message: Message;
  onClose: (seq: number) => void;
}) {
  const { seq, duration_s } = message;
  useEffect(() => {
    if (duration_s <= 0) return;
    const timer = setTimeout(() => onClose(seq), duration_s * 1000);
    return () => clearTimeout(timer);
  }, [seq, duration_s, onClose]);

  return (
    <main className="flex h-full flex-col gap-3 bg-white p-6">
      <h1 className="flex items-center gap-2 font-bold text-muted">
        <Icon name="message" />
        {t("msg.title")}
      </h1>
      <p role="alert" className="min-h-0 flex-1 overflow-y-auto text-2xl leading-tight font-bold break-words whitespace-pre-wrap">
        {message.text}
      </p>
      <div className="flex gap-2">
        <Button autoFocus onClick={() => onClose(seq)}>
          {t("common.ok")}
        </Button>
        {message.folder !== null && (
          <Button kind="secondary" onClick={openFolder}>
            {t("files.open")}
          </Button>
        )}
      </div>
    </main>
  );
}
