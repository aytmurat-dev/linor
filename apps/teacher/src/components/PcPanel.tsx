import type { GuardNowData } from "@linor/proto";
import { Button, errorText, IconButton, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { clock } from "../text";
import { pcNotes, Picture, TONES } from "./PcCard";

const REFRESH_MS = 5_000;

/** What happens on one computer now (2.8.8), and what is done with it alone. */
export function PcPanel({ pc, onClose, onView, onAssign, onLogout }: {
  pc: api.PcInfo;
  onClose: () => void;
  /** These need the room; without it they are not there. */
  onView?: () => void;
  onAssign?: () => void;
  onLogout?: () => void;
}) {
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

  const notes = pcNotes(pc);
  return (
    <section aria-label={pc.pc_name} className="flex animate-in flex-col gap-3.5">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 className="truncate text-xl leading-tight font-extrabold">{pc.student?.name ?? pc.pc_name}</h2>
          <p className="truncate text-xs text-muted">
            {[pc.student ? pc.pc_name : "", pc.user ?? "", pc.path ? t(`net.path_${pc.path}`) : ""].filter((x) => x !== "").join(", ")}
          </p>
        </div>
        <IconButton icon="x" label={t("now.close")} onClick={onClose} className="-mt-1.5 -mr-2" />
      </div>
      {connected && (
        <div className="relative aspect-video overflow-hidden rounded-sm">
          <Picture pc={pc} />
        </div>
      )}
      {onView && (
        <Button icon="eye" onClick={onView}>
          {t("view.open")}
        </Button>
      )}
      {notes.length > 0 && (
        <ul className="flex flex-col gap-1">
          {notes.map(({ text, tone }) => (
            <li key={text} className={`text-[0.9375rem] font-semibold ${TONES[tone]}`}>
              {text}
            </li>
          ))}
        </ul>
      )}
      {!connected ? (
        <p className="text-muted">{t("now.offline")}</p>
      ) : (
        <>
          {error !== undefined && <p className="text-danger">{error}</p>}
          {now === undefined ? (
            error === undefined && <p className="text-muted">{t("common.wait")}</p>
          ) : (
            <>
              <div>
                <h3 className="text-[0.9375rem] font-bold">{t("now.program")}</h3>
                {now.active ? (
                  <>
                    <p className="font-semibold break-all">{now.active.exe}</p>
                    <p className="break-words">{now.active.title}</p>
                    <p className="text-xs text-muted">{t("now.since", { time: clock(now.active.since_ms) })}</p>
                  </>
                ) : (
                  <p className="text-muted">{t("now.no_program")}</p>
                )}
              </div>
              <div>
                <h3 className="text-[0.9375rem] font-bold">{t("now.hosts")}</h3>
                {now.hosts.length === 0 && <p className="text-muted">{t("now.no_hosts")}</p>}
                <ul className="text-[0.9375rem]">
                  {now.hosts.map((h) => (
                    <li key={`${h.ts_ms} ${h.host}`} className="flex justify-between gap-2.5 border-b border-line py-1.5">
                      <span className="min-w-0">
                        <span className="font-semibold break-all select-text">{h.host}</span>
                        {h.action === "block" && (
                          <>
                            {" "}
                            <span className="text-danger">{t("now.blocked")}</span>
                          </>
                        )}
                      </span>
                      <span className="text-muted tabular-nums">{clock(h.ts_ms).slice(0, 5)}</span>
                    </li>
                  ))}
                </ul>
              </div>
            </>
          )}
        </>
      )}
      {onAssign && (
        <div className="flex flex-wrap gap-2">
          <Button kind="secondary" small icon="person" onClick={onAssign}>
            {t("student.assign")}
          </Button>
          {onLogout && (
            <Button kind="secondary" small onClick={onLogout}>
              {t("student.logout")}
            </Button>
          )}
        </div>
      )}
    </section>
  );
}
