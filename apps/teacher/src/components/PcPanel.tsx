import type { GuardNowData } from "@linor/proto";
import { errorText, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { clock } from "../text";

const REFRESH_MS = 5_000;

/** What happens on one computer now (2.8.8). */
export function PcPanel({ pc, onClose }: { pc: api.PcInfo; onClose: () => void }) {
  const [now, setNow] = useState<GuardNowData>();
  const [error, setError] = useState<string>();
  const { agent_pk: pk, connected } = pc;

  useEffect(() => {
    if (!connected) return;
    let open = true;
    const load = async () => {
      try {
        const data = await api.guardNow(pk);
        if (!open) return;
        setNow(data);
        setError(undefined);
      } catch (e) {
        if (open) setError(errorText(api.toAppError(e).code));
      }
    };
    void load();
    const timer = setInterval(() => void load(), REFRESH_MS);
    return () => {
      open = false;
      clearInterval(timer);
    };
  }, [pk, connected]);

  return (
    <section aria-label={pc.pc_name}>
      <div className="flex items-center justify-between gap-2">
        <h2 className="min-w-0 truncate text-base font-semibold">{pc.pc_name}</h2>
        <button
          type="button"
          aria-label={t("now.close")}
          title={t("now.close")}
          onClick={onClose}
          className="rounded px-2 text-lg leading-none text-muted hover:bg-ground"
        >
          &times;
        </button>
      </div>
      {!connected ? (
        <p className="mt-3 text-muted">{t("now.offline")}</p>
      ) : (
        <>
          {error !== undefined && <p className="mt-3 text-danger">{error}</p>}
          {now === undefined ? (
            error === undefined && <p className="mt-3 text-muted">{t("common.wait")}</p>
          ) : (
            <>
              <h3 className="mt-4 text-xs text-muted">{t("now.program")}</h3>
              {now.active ? (
                <>
                  <p className="font-medium break-all">{now.active.exe}</p>
                  <p className="break-words">{now.active.title}</p>
                  <p className="text-xs text-muted">
                    {t("now.since", { time: clock(now.active.since_ms) })}
                  </p>
                </>
              ) : (
                <p className="text-muted">{t("now.no_program")}</p>
              )}
              <h3 className="mt-4 text-xs text-muted">{t("now.hosts")}</h3>
              {now.hosts.length === 0 && <p className="text-muted">{t("now.no_hosts")}</p>}
              <ul>
                {now.hosts.map((h) => (
                  <li key={`${h.ts_ms} ${h.host}`} className="border-b border-line py-1 last:border-0">
                    <span className="block break-all select-text">{h.host}</span>
                    <span className="flex justify-between text-xs text-muted">
                      <span className="tabular-nums">{clock(h.ts_ms)}</span>
                      {h.action === "block" && (
                        <span className="text-danger">{t("now.blocked")}</span>
                      )}
                    </span>
                  </li>
                ))}
              </ul>
            </>
          )}
        </>
      )}
    </section>
  );
}
