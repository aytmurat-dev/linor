import { Button, Card, errorText, t } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { ConfirmModal } from "../components/ConfirmModal";
import { useStore } from "../store";
import { dateTime } from "../text";

const REFRESH_MS = 1_000;
const HEAD = "py-1.5 pr-3 text-left text-xs font-normal text-muted";
const CELL = "py-1.5 pr-3 align-top";

const COLORS: Partial<Record<api.PcUpdateState, string>> = {
  current: "text-ok",
  outdated: "text-warn",
  offline: "text-muted",
  rolled_back: "text-danger",
  error: "text-danger",
};

function stateText(pc: api.PcUpdate): string {
  switch (pc.state) {
    case "unknown":
      return pc.online ? t("pc.online") : t("pc.offline");
    case "sending":
      return t("update.state_sending", { percent: pc.percent });
    case "error":
      return pc.error === "update_need_setup"
        ? t("update.need_setup")
        : `${t("update.state_error")}: ${errorText(pc.error ?? "")}`;
    default:
      return t(`update.state_${pc.state}`);
  }
}

/** The new version can be sent to this computer. */
const ready = (pc: api.PcUpdate) => ["outdated", "waiting", "error"].includes(pc.state);

/** Update of the student programs (3.3). */
export function UpdateTab() {
  const { rooms, run, notify } = useStore();
  const [status, setStatus] = useState<api.UpdateStatus>();
  const [chosen, setChosen] = useState<string>();
  const [working, setWorking] = useState(false);
  const [asking, setAsking] = useState(false);

  const load = useCallback(async () => {
    try {
      setStatus(await api.updateStatus());
    } catch (e) {
      // The section closed itself; its event opens another page.
      if (api.toAppError(e).code !== "admin_locked") throw e;
    }
  }, []);
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), REFRESH_MS);
    return () => clearInterval(timer);
  }, [load]);

  const act = async (action: () => Promise<void>) => {
    setWorking(true);
    await run(action);
    await load();
    setWorking(false);
  };
  const choose = () =>
    act(async () => {
      const path = await api.choosePackage();
      if (path === null) return;
      await api.updateLoadPackage(path);
      notify(t("update.loaded"));
    });

  if (status === undefined) return null;
  const { package: pack, tested, pcs } = status;
  const target = pcs.find((pc) => pc.agent_pk === chosen && ready(pc));
  return (
    <div className="space-y-4">
      {status.rolled_back && (
        <div role="alert" className="flex items-center gap-4 rounded-md bg-danger/10 p-3 text-danger">
          <p className="flex-1 font-medium">
            {t("update.rolled_back", {
              names: pcs.filter((pc) => pc.state === "rolled_back").map((pc) => pc.pc_name).join(", "),
            })}
          </p>
          <Button kind="secondary" disabled={working} onClick={() => setAsking(true)}>
            {t("update.go_on")}
          </Button>
        </div>
      )}
      <Card>
        <div className="flex items-start gap-4">
          <div className="min-w-0 flex-1">
            {pack === null ? (
              <p>{t("update.none")}</p>
            ) : (
              <>
                <h2 className="text-base font-semibold">
                  {t("update.version", { version: pack.version })}
                </h2>
                <p className="text-muted">
                  {t("update.date", { date: dateTime(pack.created_ms) })}
                </p>
              </>
            )}
            <p className="mt-1 text-xs text-muted">{t("update.help")}</p>
          </div>
          <Button kind="secondary" disabled={working} onClick={() => void choose()}>
            {t("update.choose")}
          </Button>
        </div>
        {pack !== null && (
          <details className="mt-3">
            <summary className="cursor-pointer font-medium">
              {t("update.files", { count: pack.files.length })}
            </summary>
            <ul>
              {pack.files.map((file) => (
                <li key={file.name} className="flex max-w-md justify-between py-1">
                  <span className="font-mono">{file.name}</span>
                  <span className="text-muted">
                    {t("update.file_size", { size: (file.size / 1_048_576).toFixed(1) })}
                  </span>
                </li>
              ))}
            </ul>
          </details>
        )}
      </Card>
      <Card>
        <div className="flex flex-wrap items-center gap-3">
          <Button
            disabled={working || target === undefined}
            onClick={() => target && void act(() => api.updatePush([target.agent_pk]))}
          >
            {t("update.try_one")}
          </Button>
          <Button
            kind="secondary"
            disabled={working || !tested || !pcs.some(ready)}
            onClick={() => void act(() => api.updatePush("all"))}
          >
            {t("update.to_all")}
          </Button>
          {pcs.some((pc) => pc.state === "sending") && (
            <Button kind="secondary" onClick={() => void run(api.updateStop).then(load)}>
              {t("update.stop")}
            </Button>
          )}
          <label className="ml-auto flex items-center gap-2" title={t("update.auto_help")}>
            <input
              type="checkbox"
              checked={status.auto}
              disabled={working || (!tested && !status.auto)}
              onChange={(e) => {
                const on = e.target.checked;
                void act(() => api.updateAutoSet(on));
              }}
            />
            {t("update.auto")}
          </label>
        </div>
        {pack !== null && !tested && !status.rolled_back && (
          <p className="mt-2 text-xs text-muted">{t("update.not_tested")}</p>
        )}
        {pcs.length === 0 ? (
          <p className="mt-4 text-muted">{t("update.no_pcs")}</p>
        ) : (
          <table className="mt-4 w-full">
            <thead>
              <tr>
                <th className="w-8" />
                <th className={HEAD}>{t("pcs.name")}</th>
                <th className={HEAD}>{t("policy.room")}</th>
                <th className={HEAD}>{t("pcs.version")}</th>
                <th className={HEAD}>{t("pcs.state")}</th>
              </tr>
            </thead>
            <tbody>
              {rooms.flatMap((room) =>
                pcs
                  .filter((pc) => pc.room_id === room.room_id)
                  .map((pc) => (
                    <tr key={pc.agent_pk} className="border-t border-line">
                      <td className={CELL}>
                        <input
                          type="radio"
                          name="update-target"
                          aria-label={t("update.pick", { name: `${room.name}, ${pc.pc_name}` })}
                          checked={target === pc}
                          disabled={!ready(pc)}
                          onChange={() => setChosen(pc.agent_pk)}
                        />
                      </td>
                      <td className={`${CELL} font-medium`}>{pc.pc_name}</td>
                      <td className={CELL}>{room.name}</td>
                      <td className={CELL}>{pc.version}</td>
                      <td className={`${CELL} w-1/2 ${COLORS[pc.state] ?? ""}`}>
                        {stateText(pc)}
                        {pc.state === "sending" && (
                          <progress className="ml-3 w-32" max={100} value={pc.percent} />
                        )}
                      </td>
                    </tr>
                  )),
              )}
            </tbody>
          </table>
        )}
      </Card>
      {asking && (
        <ConfirmModal
          title={t("update.go_on")}
          action={t("update.go_on")}
          danger
          onConfirm={() => {
            setAsking(false);
            void act(api.updateGoOn);
          }}
          onClose={() => setAsking(false)}
        >
          <p>{t("update.go_on_confirm")}</p>
        </ConfirmModal>
      )}
    </div>
  );
}
