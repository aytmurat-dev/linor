import { Button, Modal, SelectField, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";

const two = (n: number) => String(n).padStart(2, "0");

/** Shows a code that binds computers to a room for ten minutes (8.4.2). */
export function PairModal({ onClose }: { onClose: () => void }) {
  const { rooms, selectedRoom, run } = useStore();
  const [room, setRoom] = useState(selectedRoom ?? rooms[0]?.room_id ?? "");
  const [code, setCode] = useState<api.PairCode>();
  /** Too many questions: other computers get no answer to this code. */
  const [full, setFull] = useState(false);
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1_000);
    const stop = api.onPairFull(() => setFull(true));
    return () => {
      clearInterval(timer);
      void stop.then((f) => f());
      void api.pairStop().catch(() => undefined);
    };
  }, []);

  const start = () =>
    run(async () => {
      setCode(undefined);
      setFull(false);
      setCode(await api.pairStart(room));
      setNow(Date.now());
    });
  const left = code ? Math.max(0, Math.ceil((code.until_ms - now) / 1000)) : 0;
  return (
    <Modal
      title={t("pair.title")}
      onClose={onClose}
      footer={
        <>
          <Button kind="secondary" onClick={onClose}>
            {t("common.close")}
          </Button>
          <Button disabled={room === ""} onClick={() => void start()}>
            {t(code ? "pair.again" : "pair.start")}
          </Button>
        </>
      }
    >
      <SelectField
        label={t("policy.room")}
        value={room}
        onChange={(next) => {
          setRoom(next);
          setCode(undefined);
          void api.pairStop().catch(() => undefined);
        }}
        options={rooms.map((r) => ({ value: r.room_id, text: r.name }))}
      />
      {code && left > 0 && (
        <div className="mt-4 text-center">
          <p className="font-mono text-4xl font-semibold tracking-widest select-text">{code.code}</p>
          <p className="mt-1 text-muted tabular-nums">
            {t("pair.left", { time: `${Math.floor(left / 60)}:${two(left % 60)}` })}
          </p>
        </div>
      )}
      {code && full && (
        <p role="alert" className="mt-4 text-warn">
          {t("pair.full")}
        </p>
      )}
      {code && left === 0 && (
        <p role="alert" className="mt-4 text-warn">
          {t("pair.expired")}
        </p>
      )}
      <p className="mt-4 whitespace-pre-line text-muted">{t("pair.help")}</p>
    </Modal>
  );
}
