import { Button, IconButton, t } from "@linor/ui-kit";
import { useEffect, useId, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";

const COMMAND = "linor-student-setup.exe";

/** Shows a code that binds computers to a room for ten minutes (8.4.2). It ends with the panel. */
export function PairPanel({ roomId, onClose }: { roomId: string; onClose: () => void }) {
  const run = useStore((s) => s.run);
  const id = useId();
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
      setCode(await api.pairStart(roomId));
      setNow(Date.now());
    });
  const left = code ? Math.max(0, Math.ceil((code.until_ms - now) / 1000)) : 0;
  const trouble = code && (full ? t("pair.full") : left === 0 ? t("pair.expired") : undefined);
  const command = (words: string) => <code className="font-mono font-bold select-text">{`${COMMAND} ${words}`}</code>;
  return (
    <section aria-labelledby={id} className="mb-7 flex animate-in flex-wrap items-start gap-x-10 gap-y-5 rounded-lg bg-ground px-6 py-5">
      <div className="min-w-0 flex-1 basis-90">
        <h2 id={id} className="mb-3 text-xl leading-tight font-extrabold">
          {t("pair.new_title")}
        </h2>
        <ol className="list-decimal space-y-2 pl-5 marker:font-bold">
          <li>{t("pair.step_open")}</li>
          <li>
            {t("pair.step_type")} {command("install --pair")}
          </li>
          <li>{t("pair.step_code")}</li>
        </ol>
        <p className="mt-3 text-sm text-muted">
          {t("pair.many")} {t("pair.installed")} {command("pair")}
        </p>
      </div>
      <div className="flex basis-64 flex-col items-start gap-2 pt-1">
        {code && left > 0 && (
          <>
            <p className="font-mono text-4xl font-semibold tracking-widest select-text">{code.code}</p>
            <p className="text-muted tabular-nums">
              {t("pair.left", { time: `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}` })}
            </p>
          </>
        )}
        {trouble !== undefined && (
          <p role="alert" className="font-semibold text-warn">
            {trouble}
          </p>
        )}
        {(!code || trouble !== undefined) && <Button onClick={() => void start()}>{t(code ? "pair.again" : "pair.start")}</Button>}
      </div>
      <IconButton icon="x" label={t("common.close")} onClick={onClose} />
    </section>
  );
}
