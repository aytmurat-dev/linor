import type { FreezeGetData, FreezeState } from "@linor/proto";
import { Button, errorText, Note, SelectField, t, Tag, type Tone } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { FreezeModal, RestartModal, ThawModal } from "../components/FreezeModals";
import { PageHead } from "../components/PageHead";
import { TD as CELL, TH as HEAD } from "../components/table";
import { LoadError, useLoad } from "../load";
import { reportResults, useStore } from "../store";

const REFRESH_MS = 30_000;
/** Below this the free space is red; the computer sends `disk_low` at the same limit. */
const DISK_LOW_MB = 5 * 1024;
/** Time for students to save their work after the notice on their screen. */
const RESTART_DELAY_S = 30;

/** Blue is frozen, yellow is open to changes. */
const TONES = { frozen: "blue", thawed: "yellow", unavailable: "red" } as const satisfies Record<FreezeState, Tone>;
const TILES: Record<FreezeState, string> = {
  frozen: "bg-link-soft",
  thawed: "bg-sun-soft",
  unavailable: "bg-danger-soft",
};

const gb = (mb: number) => (mb / 1024).toFixed(1);

function bootsText({ current, next, thaw_boots_left }: FreezeGetData): string {
  if (next === "thawed" && thaw_boots_left === 0) return t("freeze.boots_forever");
  return next === "thawed" || current === "thawed" ? String(thaw_boots_left) : "-";
}

function Cells({ pc }: { pc: api.PcFreeze }) {
  const { data } = pc;
  if (data === null) {
    return (
      <td colSpan={5} className={`${CELL} ${pc.error === null ? "text-muted" : "text-danger"}`}>
        {pc.error === null ? t("pc.offline") : `${t("pc.error")}: ${errorText(pc.error)}`}
      </td>
    );
  }
  const { current, next, overlay } = data;
  return (
    <>
      <td className={CELL}>
        <Tag tone={TONES[current]}>{t(`freeze.state_${current}`)}</Tag>
      </td>
      <td className={CELL}>{t(`freeze.state_${next}`)}</td>
      <td className={CELL}>{bootsText(data)}</td>
      <td className={CELL}>
        {current === "frozen" && overlay.max_mb > 0 ? (
          <span className="flex flex-wrap items-center gap-x-3">
            <progress className="w-24" max={overlay.max_mb} value={overlay.used_mb} />
            <span className="whitespace-nowrap">
              {t("freeze.overlay_use", { used: gb(overlay.used_mb), max: gb(overlay.max_mb) })}
            </span>
          </span>
        ) : (
          "-"
        )}
      </td>
      <td
        className={`${CELL} whitespace-nowrap ${data.disk_free_mb < DISK_LOW_MB ? "font-bold text-danger" : ""}`}
      >
        {t("freeze.size_gb", { size: gb(data.disk_free_mb) })}
      </td>
    </>
  );
}

function FreezeSheet({ roomId, freezeOk }: { roomId: string; freezeOk: boolean }) {
  const { snapshot, run, notify } = useStore();
  const [rows, setRows] = useState<api.PcFreeze[]>();
  const [asking, setAsking] = useState(false);
  const [working, setWorking] = useState(false);
  const [selection, setSelection] = useState<string[]>([]);
  const [dialog, setDialog] = useState<"freeze" | "thaw" | "restart">();
  const current = useRef<Promise<void>>(undefined);
  // A computer that is being frozen answers only after that.
  const paused = useRef(false);

  const ask = useCallback(async () => {
    setAsking(true);
    try {
      setRows(await api.freezeStatus(roomId));
    } finally {
      current.current = undefined;
      setAsking(false);
    }
  }, [roomId]);
  const { load: start, failed } = useLoad(ask);
  const load = useCallback(() => (current.current ??= start()), [start]);
  useEffect(() => {
    void load();
    const timer = setInterval(() => {
      if (!paused.current) void load();
    }, REFRESH_MS);
    return () => clearInterval(timer);
  }, [load]);

  const online = rows?.filter((pc) => pc.online) ?? [];
  const chosen = online.filter((pc) => selection.includes(pc.agent_pk));
  // Chosen computers that went offline do not turn the choice into the whole room.
  const some = selection.length > 0;
  const affected = some ? chosen : online;
  const targets: api.Targets = some ? chosen.map((pc) => pc.agent_pk) : "all";
  // Only the owner of the lesson may restart computers (E.5).
  const mine = snapshot?.room_id === roomId && snapshot.lesson?.mine === true;

  const act = async (action: () => Promise<api.ActionResult[]>) => {
    setDialog(undefined);
    setWorking(true);
    paused.current = true;
    await run(async () => {
      const results = await action();
      notify(t("freeze.done", { count: results.filter((r) => r.error === null).length }));
      reportResults(results, (pk) => rows?.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk);
    });
    paused.current = false;
    setWorking(false);
    // An answer that was already on its way is out of date.
    await current.current;
    await load();
  };
  const toggle = (pk: string, on: boolean) =>
    setSelection(on ? [...selection, pk] : selection.filter((x) => x !== pk));
  const dialogProps = {
    count: affected.length,
    onSend: (args: api.FreezeSetArgs) => void act(() => api.freezeSet(roomId, targets, args)),
    onClose: () => setDialog(undefined),
  };
  const idle = !working && affected.length > 0;

  return (
    <>
      <LoadError text={failed} onRetry={() => void load()} />
      {rows?.length === 0 && <p className="text-muted">{t("pcs.empty")}</p>}
      {rows !== undefined && rows.length > 0 && (
        <div className="mb-5 grid grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] gap-1.5">
          {rows.map((pc) => (
            <label
              key={pc.agent_pk}
              className={`flex min-h-24 flex-col justify-between rounded-lg p-3 has-checked:outline-3 has-checked:outline-ink ${pc.data ? TILES[pc.data.current] : "bg-sunk text-muted"}`}
            >
              <span className="flex items-start justify-between gap-2">
                <span className="truncate font-tall text-3xl leading-none font-extrabold">{pc.pc_name}</span>
                <input
                  type="checkbox"
                  aria-label={t("freeze.pick", { name: pc.pc_name })}
                  checked={selection.includes(pc.agent_pk)}
                  disabled={!pc.online && !selection.includes(pc.agent_pk)}
                  onChange={(e) => toggle(pc.agent_pk, e.target.checked)}
                />
              </span>
              <span aria-hidden className="text-sm leading-tight font-semibold">
                {pc.data === null
                  ? t(pc.error === null ? "pc.offline" : "pc.error")
                  : t(`freeze.state_${pc.data.current}`)}
              </span>
            </label>
          ))}
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <label className="mr-2 flex items-center gap-2.5 font-semibold">
          <input
            type="checkbox"
            aria-label={t("freeze.pick_all")}
            checked={chosen.length > 0 && chosen.length === online.length}
            disabled={online.length === 0 && !some}
            onChange={(e) => setSelection(e.target.checked ? online.map((pc) => pc.agent_pk) : [])}
          />
          {some ? t("freeze.selected", { count: chosen.length }) : t("freeze.pick_all")}
        </label>
        <Button icon="snow" disabled={!idle || !freezeOk} onClick={() => setDialog("freeze")}>
          {t("freeze.freeze")}
        </Button>
        <Button kind="secondary" disabled={!idle} onClick={() => setDialog("thaw")}>
          {t("freeze.thaw")}
        </Button>
        <Button kind="secondary" icon="restore" disabled={!idle || !mine} onClick={() => setDialog("restart")}>
          {t("freeze.restart")}
        </Button>
        {working && <span role="status">{t("common.wait")}</span>}
        <Button kind="bare" icon="refresh" className="ml-auto" disabled={asking || working} onClick={() => void load()}>
          {asking ? t("common.wait") : t("freeze.ask")}
        </Button>
      </div>
      {!mine && <p className="mt-2 text-xs text-muted">{t("freeze.need_lesson")}</p>}
      {rows !== undefined && rows.length > 0 && (
        <section className="mt-9">
          <h2 className="mb-3 text-xl font-extrabold">{t("freeze.details")}</h2>
          <table className="w-full">
            <thead>
              <tr>
                <th className={HEAD}>{t("pcs.name")}</th>
                <th className={HEAD}>{t("freeze.current")}</th>
                <th className={HEAD}>{t("freeze.next")}</th>
                <th className={HEAD}>{t("freeze.boots_left")}</th>
                <th className={HEAD}>{t("freeze.overlay")}</th>
                <th className={HEAD}>{t("freeze.disk_free")}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((pc) => (
                <tr key={pc.agent_pk}>
                  <td className={`${CELL} font-bold whitespace-nowrap`}>{pc.pc_name}</td>
                  <Cells pc={pc} />
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
      {dialog === "freeze" && (
        <FreezeModal {...dialogProps} first={affected.some((pc) => pc.first)} />
      )}
      {dialog === "thaw" && <ThawModal {...dialogProps} />}
      {dialog === "restart" && (
        <RestartModal
          {...dialogProps}
          onSend={() => void act(() => api.powerSend(targets, "restart", RESTART_DELAY_S))}
        />
      )}
    </>
  );
}

/** Freezing of the computers of one room (3.7). */
export function FreezeTab() {
  const { rooms, selectedRoom } = useStore();
  const [chosen, setChosen] = useState(selectedRoom);
  const [options, setOptions] = useState<api.PolicyOptions>();
  const { run } = useStore();
  useEffect(() => void run(async () => setOptions(await api.policyOptions())), [run]);
  const room = rooms.find((r) => r.room_id === chosen) ?? rooms[0];
  if (room === undefined) return <p className="text-muted">{t("policy.no_rooms")}</p>;
  return (
    <>
      <PageHead title={t("admin.tab_freeze")} help={t("freeze.help")}>
        <SelectField
          className="w-60"
          label={t("policy.room")}
          value={room.room_id}
          onChange={setChosen}
          options={rooms.map((r) => ({ value: r.room_id, text: r.name }))}
        />
      </PageHead>
      <FreezeSheet key={room.room_id} roomId={room.room_id} freezeOk={options?.freeze_ok === true} />
      <Note tone={options?.freeze_ok === false ? "yellow" : "grey"} icon="refresh" role="note" className="mt-9">
        {t(options?.freeze_ok === false ? "error.freeze_off" : "freeze.update_hint")}
      </Note>
    </>
  );
}
