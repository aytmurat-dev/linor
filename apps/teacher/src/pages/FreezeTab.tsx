import type { FreezeGetData, FreezeState } from "@linor/proto";
import { Button, errorText, Note, t, Tag, type Tone } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { CHECKLIST, FreezeModal, RestartModal, ThawModal } from "../components/FreezeModals";
import { Empty, PageHead, RoomSelect, useRoomChoice } from "../components/PageHead";
import { TD as CELL, TH as HEAD } from "../components/table";
import { LoadError, useLoad } from "../load";
import { useStore } from "../store";

const REFRESH_MS = 30_000;
/** Below this the free space is red; the computer sends `disk_low` at the same limit. */
const DISK_LOW_MB = 5 * 1024;
/** Time for students to save their work after the notice on their screen. */
const RESTART_DELAY_S = 30;

/** Blue is frozen, yellow is open to changes. */
const TONES = { frozen: "blue", thawed: "yellow", unavailable: "red" } as const satisfies Record<FreezeState, Tone>;
const TILES: Record<FreezeState, string> = {
  frozen: "bg-link-soft text-link",
  thawed: "bg-sun-soft text-warn",
  unavailable: "bg-danger-soft text-danger-strong",
};
/** Parts of the overlay; a full one restarts the computer. */
const OVERLAY_HIGH = 0.75;
const OVERLAY_FULL = 0.9;

const gb = (mb: number) => {
  const size = mb / 1024;
  return size.toFixed(size < 10 ? 1 : 0).replace(".", ",");
};

const overlayUse = (pc: api.PcFreeze): number | null =>
  pc.data?.current === "frozen" && pc.data.overlay.max_mb > 0
    ? pc.data.overlay.used_mb / pc.data.overlay.max_mb
    : null;

function tileText({ data, error }: api.PcFreeze): string {
  if (data === null) return t(error === null ? "pc.offline" : "pc.error");
  const { current, next, thaw_boots_left: left } = data;
  if (current === "thawed" && next === "thawed")
    return t("freeze.thawed_now", { boots: left === 0 ? t("freeze.boots_forever") : t("freeze.boots", { count: left }) });
  return current === next ? t(`freeze.state_${current}`) : t(next === "thawed" ? "freeze.will_thaw" : "freeze.will_freeze");
}

function nextText({ current, next, thaw_boots_left: left }: FreezeGetData): string {
  if (next === "unavailable") return "–";
  if (next === "frozen") return t(current === "frozen" ? "freeze.state_frozen" : "freeze.next_freeze");
  const boots = left === 0 ? t("freeze.boots_forever") : t("freeze.boots_option", { count: left });
  if (current === "thawed" && left === 0) return t("freeze.thawed_now", { boots });
  return t(current === "thawed" ? "freeze.next_stay" : "freeze.next_thaw", { boots });
}

function Cells({ pc }: { pc: api.PcFreeze }) {
  const { data } = pc;
  if (data === null)
    return pc.error === null ? (
      <>
        <td className={CELL}>
          <Tag>{t("pc.offline")}</Tag>
        </td>
        <td className={CELL}>–</td>
        <td className={CELL}>–</td>
        <td className={`${CELL} text-right`}>–</td>
      </>
    ) : (
      <td colSpan={4} className={`${CELL} text-danger`}>
        {`${t("pc.error")}: ${errorText(pc.error)}`}
      </td>
    );
  const { current, overlay } = data;
  const use = overlayUse(pc);
  return (
    <>
      <td className={CELL}>
        <Tag tone={TONES[current]}>{t(`freeze.state_${current}`)}</Tag>
      </td>
      <td className={CELL}>{nextText(data)}</td>
      <td className={CELL}>
        {use === null ? (
          "–"
        ) : (
          <span className="flex flex-wrap items-center gap-x-3">
            <progress
              className={`w-24 ${use >= OVERLAY_FULL ? "text-danger" : use >= OVERLAY_HIGH ? "text-sun" : ""}`}
              max={overlay.max_mb}
              value={overlay.used_mb}
            />
            <span className="whitespace-nowrap">
              {t("freeze.overlay_use", { used: gb(overlay.used_mb), max: gb(overlay.max_mb) })}
            </span>
          </span>
        )}
      </td>
      <td
        className={`${CELL} text-right whitespace-nowrap ${data.disk_free_mb < DISK_LOW_MB ? "font-bold text-danger" : ""}`}
      >
        {t("freeze.size_gb", { size: gb(data.disk_free_mb) })}
      </td>
    </>
  );
}

type Dialog = { kind: "freeze" | "thaw" } | { kind: "restart"; pks: string[] };

/** Freezing of the computers of one room (3.7). */
function FreezeRoom({ roomId, freezeOk, onRoom }: {
  roomId: string;
  /** Not known before the first answer. */
  freezeOk: boolean | undefined;
  onRoom: (roomId: string) => void;
}) {
  const { snapshot, run, notify } = useStore();
  const [rows, setRows] = useState<api.PcFreeze[]>();
  const [asking, setAsking] = useState(false);
  const [working, setWorking] = useState(false);
  const [selection, setSelection] = useState<string[]>([]);
  const [dialog, setDialog] = useState<Dialog>();
  const [details, setDetails] = useState(false);
  const [checked, setChecked] = useState<string[]>([]);
  const [results, setResults] = useState<api.ActionResult[]>([]);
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
  const pks = chosen.map((pc) => pc.agent_pk);
  // Only the owner of the lesson may restart computers (E.5).
  const mine = snapshot?.room_id === roomId && snapshot.lesson?.mine === true;
  const first = rows?.some((pc) => pc.first) === true;
  const unready = chosen.some((pc) => pc.first) && checked.length < CHECKLIST.length;
  const fullest = online.reduce<api.PcFreeze | undefined>(
    (a, b) => ((overlayUse(b) ?? 0) > ((a && overlayUse(a)) ?? 0) ? b : a),
    undefined,
  );
  const use = (fullest && overlayUse(fullest)) ?? 0;

  const act = async (action: () => Promise<api.ActionResult[]>) => {
    setDialog(undefined);
    setWorking(true);
    paused.current = true;
    await run(async () => {
      const done = await action();
      setResults(done);
      if (done.every((r) => r.error === null)) {
        notify(t("freeze.done", { count: done.length }));
        setSelection([]);
      }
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
    count: chosen.length,
    onSend: (args: api.FreezeSetArgs) => void act(() => api.freezeSet(roomId, pks, args)),
    onClose: () => setDialog(undefined),
  };
  const idle = !working && chosen.length > 0;
  const refused = results.filter((r) => r.error !== null);
  const nameOf = (pk: string) => rows?.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk;

  return (
    <>
      <PageHead
        title={t(details ? "freeze.details_title" : "admin.tab_freeze")}
        help={t(details ? "freeze.details_help" : "freeze.help")}
      >
        <div className="flex flex-wrap items-end gap-2">
          <RoomSelect value={roomId} onChange={onRoom} />
          {details && (
            <>
              <Button kind="secondary" icon="refresh" disabled={asking || working} onClick={() => void load()}>
                {asking ? t("common.wait") : t("freeze.ask")}
              </Button>
              <Button kind="secondary" icon="back" onClick={() => setDetails(false)}>
                {t("common.back")}
              </Button>
            </>
          )}
        </div>
      </PageHead>
      <LoadError text={failed} onRetry={() => void load()} />
      {freezeOk === false && (
        <Note role="note" className="mb-6">
          {t("error.freeze_off")}
        </Note>
      )}
      {refused.length > 0 && (
        <Note role="alert" className="mb-6">
          <strong>{t("freeze.partly", { done: results.length - refused.length, failed: refused.length })}</strong>
          {refused.map((r) => (
            <p key={r.agent_pk} className="font-normal">{`${nameOf(r.agent_pk)}: ${errorText(r.error ?? "")}`}</p>
          ))}
        </Note>
      )}
      {rows?.length === 0 && <Empty icon="apps" title={t("pcs.empty_title")} text={t("pcs.empty_text")} />}
      {rows !== undefined && rows.length > 0 && !details && (
        <>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] gap-1.5">
            {rows.map((pc) => (
              <label
                key={pc.agent_pk}
                className={`flex min-h-23 flex-col justify-between rounded-md px-3.5 py-3 -outline-offset-3 has-checked:outline-3 has-checked:outline-ink has-focus-visible:outline-3 has-focus-visible:outline-accent ${pc.data ? TILES[pc.data.current] : "bg-ground text-muted"} ${pc.online ? "cursor-pointer" : ""}`}
              >
                <input
                  type="checkbox"
                  className="sr-only!"
                  aria-label={t("freeze.pick", { name: pc.pc_name })}
                  checked={selection.includes(pc.agent_pk)}
                  disabled={!pc.online && !selection.includes(pc.agent_pk)}
                  onChange={(e) => toggle(pc.agent_pk, e.target.checked)}
                />
                <span className="truncate font-tall text-[1.75rem] leading-none font-extrabold">{pc.pc_name}</span>
                <span className="text-sm leading-tight font-semibold">{tileText(pc)}</span>
              </label>
            ))}
          </div>
          <div className="mt-5 flex flex-wrap items-center gap-2">
            <strong className="mr-3 tabular-nums">{t("freeze.selected", { count: chosen.length })}</strong>
            {selection.length === 0 ? (
              <>
                <Button
                  kind="secondary"
                  disabled={online.length === 0 || working}
                  onClick={() => setSelection(online.map((pc) => pc.agent_pk))}
                >
                  {t("freeze.pick_all")}
                </Button>
                <Button kind="bare" icon="list" onClick={() => setDetails(true)}>
                  {t("freeze.details")}
                </Button>
              </>
            ) : (
              <>
                <Button
                  icon="snow"
                  disabled={!idle || freezeOk !== true || unready}
                  onClick={() => setDialog({ kind: "freeze" })}
                >
                  {t("freeze.freeze")}
                </Button>
                <Button kind="secondary" disabled={!idle} onClick={() => setDialog({ kind: "thaw" })}>
                  {t("freeze.thaw")}
                </Button>
                <Button
                  kind="secondary"
                  icon="restore"
                  disabled={!idle || !mine}
                  onClick={() => setDialog({ kind: "restart", pks })}
                >
                  {t("freeze.restart")}
                </Button>
                <Button kind="bare" disabled={working} onClick={() => setSelection([])}>
                  {t("freeze.unpick")}
                </Button>
              </>
            )}
            {working && <span role="status">{t("common.wait")}</span>}
          </div>
          {selection.length > 0 && (unready || !mine) && (
            <p className="mt-2 text-muted">
              {[freezeOk && unready && t("freeze.checklist.first"), !mine && t("freeze.need_lesson")]
                .filter(Boolean)
                .join(" ")}
            </p>
          )}
          <div className="mt-10 grid gap-x-12 gap-y-8 md:grid-cols-2">
            {first && freezeOk && (
              <fieldset>
                <legend className="mb-2 text-lg font-extrabold">{t("freeze.checklist.title")}</legend>
                <div className="space-y-3.5">
                  {CHECKLIST.map((item) => (
                    <Check
                      key={item}
                      label={t(`freeze.checklist.${item}`)}
                      on={checked.includes(item)}
                      onChange={(on) => setChecked(on ? [...checked, item] : checked.filter((x) => x !== item))}
                    />
                  ))}
                </div>
              </fieldset>
            )}
            <section>
              <h2 className="mb-2 text-lg font-extrabold">{t("freeze.updates")}</h2>
              <p>{t("freeze.update_hint")}</p>
            </section>
          </div>
        </>
      )}
      {rows !== undefined && rows.length > 0 && details && (
        <>
          <table className="w-full tabular-nums">
            <thead>
              <tr>
                <th className={`${HEAD} pl-3`}>{t("pcs.name")}</th>
                <th className={HEAD}>{t("freeze.current")}</th>
                <th className={HEAD}>{t("freeze.next")}</th>
                <th className={HEAD}>{t("freeze.overlay")}</th>
                <th className={`${HEAD} text-right!`}>{t("freeze.disk_free")}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((pc) => (
                <tr key={pc.agent_pk}>
                  <td className={`${CELL} pl-3 font-bold whitespace-nowrap`}>{pc.pc_name}</td>
                  <Cells pc={pc} />
                </tr>
              ))}
            </tbody>
          </table>
          {fullest && use >= OVERLAY_FULL && (
            <div className="mt-6 flex flex-wrap items-center gap-x-5 gap-y-2">
              <Button
                kind="secondary"
                icon="restore"
                disabled={working || !mine}
                onClick={() => setDialog({ kind: "restart", pks: [fullest.agent_pk] })}
              >
                {t("freeze.restart_one", { name: fullest.pc_name })}
              </Button>
              <p className="text-muted">
                {t("freeze.overlay_full", { percent: Math.round(use * 100) })}
                {!mine && ` ${t("freeze.need_lesson")}`}
              </p>
            </div>
          )}
        </>
      )}
      {dialog?.kind === "freeze" && <FreezeModal {...dialogProps} />}
      {dialog?.kind === "thaw" && <ThawModal {...dialogProps} />}
      {dialog?.kind === "restart" && (
        <RestartModal
          count={dialog.pks.length}
          onSend={() => void act(() => api.powerSend(dialog.pks, "restart", RESTART_DELAY_S))}
          onClose={dialogProps.onClose}
        />
      )}
    </>
  );
}

export function FreezeTab() {
  const { rooms, room, setRoomId } = useRoomChoice();
  const { run } = useStore();
  const [options, setOptions] = useState<api.PolicyOptions>();
  useEffect(() => void run(async () => setOptions(await api.policyOptions())), [run]);
  if (rooms.length === 0 || room === undefined)
    return (
      <>
        <PageHead title={t("admin.tab_freeze")} help={t("freeze.help")} />
        <Empty icon="room" title={t("rooms.empty_title")} text={t("rooms.empty_text")} />
      </>
    );
  return <FreezeRoom key={room.room_id} roomId={room.room_id} freezeOk={options?.freeze_ok} onRoom={setRoomId} />;
}
