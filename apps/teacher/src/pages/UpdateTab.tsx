import { Button, errorText, Note, t, Tag, type Tone } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import * as api from "../api";
import { ConfirmModal } from "../components/ConfirmModal";
import { PageHead } from "../components/PageHead";
import { TD as CELL, TH as HEAD } from "../components/table";
import { LoadError, useLoad } from "../load";
import { useStore } from "../store";
import { dateTime } from "../text";

const REFRESH_MS = 1_000;

const TONES: Partial<Record<api.PcUpdateState, Tone>> = {
  current: "green",
  outdated: "yellow",
  sending: "blue",
  waiting: "blue",
  rolled_back: "red",
  error: "red",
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

/** One of the three steps, green when it is behind. */
function Step({ n, title, tone, children }: { n: number; title: string; tone: string; children: ReactNode }) {
  return (
    <li className={`flex min-w-0 flex-1 basis-60 gap-4 px-5 py-4 ${tone}`}>
      <span aria-hidden className="font-tall text-5xl leading-none font-extrabold">
        {n}
      </span>
      <div className="min-w-0">
        <h2 className="text-lg font-extrabold">{title}</h2>
        {children}
      </div>
    </li>
  );
}

/** Update of the student programs (3.3). */
export function UpdateTab() {
  const { rooms, run, notify } = useStore();
  const [status, setStatus] = useState<api.UpdateStatus>();
  const [chosen, setChosen] = useState<string>();
  const [working, setWorking] = useState(false);
  const [asking, setAsking] = useState<"go_on" | "to_all">();

  const { load, failed } = useLoad(useCallback(async () => setStatus(await api.updateStatus()), []));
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

  const problem = <LoadError text={failed} onRetry={() => void load()} />;
  if (status === undefined) return problem;
  const { package: pack, tested, pcs } = status;
  const target = pcs.find((pc) => pc.agent_pk === chosen && ready(pc));
  const [done, now, later] = ["bg-green text-white", "bg-sun", "bg-sunk"];
  return (
    <>
      <PageHead title={t("admin.tab_update")} help={t("update.help")}>
        <Button kind={pack === null ? "primary" : "secondary"} icon="file" disabled={working} onClick={() => void choose()}>
          {t("update.choose")}
        </Button>
      </PageHead>
      {problem}
      {status.rolled_back && (
        <Note
          tone="red"
          role="alert"
          className="mb-6"
          action={
            <Button kind="secondary" small disabled={working} onClick={() => setAsking("go_on")}>
              {t("update.go_on")}
            </Button>
          }
        >
          {t("update.rolled_back", {
            names: pcs.filter((pc) => pc.state === "rolled_back").map((pc) => pc.pc_name).join(", "),
          })}
        </Note>
      )}
      <ol className="mb-6 flex flex-wrap overflow-hidden rounded-lg">
        <Step n={1} title={t("update.step_package")} tone={pack === null ? now : done}>
          {pack === null ? (
            <p>{t("update.none")}</p>
          ) : (
            <>
              <p className="font-semibold">{t("update.version", { version: pack.version })}</p>
              <p className="text-sm">{t("update.date", { date: dateTime(pack.created_ms) })}</p>
              <details className="dark mt-1 text-sm">
                <summary>{t("update.files", { count: pack.files.length })}</summary>
                <ul>
                  {pack.files.map((file) => (
                    <li key={file.name}>
                      {`${file.name}, ${t("update.file_size", { size: (file.size / 1_048_576).toFixed(1) })}`}
                    </li>
                  ))}
                </ul>
              </details>
            </>
          )}
        </Step>
        <Step n={2} title={t("update.step_try")} tone={pack === null ? later : tested ? done : now}>
          <p className="text-sm">
            {t(pack !== null && !tested && !status.rolled_back ? "update.not_tested" : "update.step_try_help")}
          </p>
        </Step>
        <Step n={3} title={t("update.step_all")} tone={tested ? now : later}>
          <p className="text-sm">{t("update.step_all_help")}</p>
        </Step>
      </ol>
      <div className="flex flex-wrap items-center gap-2">
        <Button
          kind={tested ? "secondary" : "primary"}
          icon="run"
          disabled={working || target === undefined}
          onClick={() => target && void act(() => api.updatePush([target.agent_pk]))}
        >
          {t("update.try_one")}
        </Button>
        <Button
          kind={tested ? "primary" : "secondary"}
          icon="send"
          disabled={working || !tested || !pcs.some(ready)}
          onClick={() => setAsking("to_all")}
        >
          {t("update.to_all")}
        </Button>
        {pcs.some((pc) => pc.state === "sending") && (
          <Button kind="bare" icon="x" onClick={() => void run(api.updateStop).then(load)}>
            {t("update.stop")}
          </Button>
        )}
        <label className="ml-3 flex items-start gap-2.5" title={t("update.auto_help")}>
          <input
            type="checkbox"
            className="mt-px"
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
      <h2 className="mt-9 mb-3 text-xl font-extrabold">{t("admin.tab_pcs")}</h2>
      {pcs.length === 0 ? (
        <p className="text-muted">{t("update.no_pcs")}</p>
      ) : (
        <table className="w-full">
          <thead>
            <tr>
              <th className={`${HEAD} w-8`} />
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
                  <tr key={pc.agent_pk}>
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
                    <td className={`${CELL} font-bold`}>{pc.pc_name}</td>
                    <td className={CELL}>{room.name}</td>
                    <td className={CELL}>{pc.version}</td>
                    <td className={`${CELL} w-1/2`}>
                      {pc.state === "error" ? (
                      <span className="font-semibold text-danger">{stateText(pc)}</span>
                      ) : (
                      <Tag tone={TONES[pc.state] ?? "grey"}>{stateText(pc)}</Tag>
                      )}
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
      {asking && (
        <ConfirmModal
          title={t(`update.${asking}`)}
          action={t(`update.${asking}`)}
          danger={asking === "go_on"}
          onConfirm={() => {
            setAsking(undefined);
            void act(asking === "go_on" ? api.updateGoOn : () => api.updatePush("all"));
          }}
          onClose={() => setAsking(undefined)}
        >
          <p>{t(`update.${asking}_confirm`, { count: pcs.filter(ready).length })}</p>
        </ConfirmModal>
      )}
    </>
  );
}
