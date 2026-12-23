import type { PowerAction } from "@linor/proto";
import { Button, t } from "@linor/ui-kit";
import { useEffect, useState, type MouseEvent } from "react";
import * as api from "../api";
import { LockModal, MessageModal, PowerModal } from "../components/ActionModals";
import { Menu, type MenuItem } from "../components/Menu";
import { InternetPanel } from "../components/InternetPanel";
import { PcCard } from "../components/PcCard";
import { PcPanel } from "../components/PcPanel";
import { reportResults, useStore } from "../store";

const POWER: PowerAction[] = ["shutdown", "restart", "logoff"];
/** Time for students to save their work after the notice on their screen. */
const POWER_DELAY_S = 30;

type Dialog = { kind: "lock" } | { kind: "message" } | { kind: "power"; action: PowerAction };

export function elapsed(fromMs: number, nowMs: number): string {
  const s = Math.max(0, Math.floor((nowMs - fromMs) / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  const minutes = `${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
  return s >= 3600 ? `${Math.floor(s / 3600)}:${minutes}` : minutes;
}

function Elapsed({ from }: { from: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return <span className="tabular-nums">{elapsed(from, now)}</span>;
}

export function RoomPage({ roomId }: { roomId: string }) {
  const { rooms, snapshot, run } = useStore();
  const [selection, setSelection] = useState<string[]>([]);
  /** Computer shown in the side panel (2.8.8). */
  const [opened, setOpened] = useState<string>();
  const [dialog, setDialog] = useState<Dialog>();
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] }>();
  const [working, setWorking] = useState(false);

  const room = rooms.find((r) => r.room_id === roomId);
  const current = snapshot?.room_id === roomId ? snapshot : null;
  const pcs = current?.pcs ?? [];
  const lesson = current?.lesson ?? null;
  const mine = lesson?.mine === true;
  const busyRoom = lesson !== null && !mine;

  // A computer may leave the room while it is selected.
  const selected = selection.filter((pk) => pcs.some((pc) => pc.agent_pk === pk));
  const openedPc = pcs.find((pc) => pc.agent_pk === opened);
  const targets: api.Targets = selected.length > 0 ? selected : "all";
  const count = selected.length > 0 ? selected.length : pcs.filter((pc) => pc.connected).length;

  const act = async (action: () => Promise<api.ActionResult[]>) => {
    setDialog(undefined);
    setMenu(undefined);
    await run(async () => {
      const results = await action();
      reportResults(results, (pk) => pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk);
    });
  };
  const unlock = () => act(() => api.lockSet(targets, { on: false, text: "" }));
  const show = (next: Dialog) => {
    setMenu(undefined);
    setDialog(next);
  };
  const powerItems = (): MenuItem[] =>
    POWER.map((action) => ({
      text: t(`power.do_${action}`),
      disabled: !mine,
      onClick: () => show({ kind: "power", action }),
    }));

  const toggleLesson = async () => {
    setWorking(true);
    await run(() => (mine ? api.lessonEnd() : api.lessonStart(roomId)));
    setWorking(false);
  };

  const select = (e: MouseEvent, pk: string) => {
    e.stopPropagation();
    if (!e.ctrlKey) {
      setSelection([pk]);
      setOpened(pk);
    } else if (selected.includes(pk)) setSelection(selected.filter((x) => x !== pk));
    else setSelection([...selected, pk]);
  };
  const openMenu = (e: MouseEvent, pc: api.PcInfo) => {
    e.preventDefault();
    if (!selected.includes(pc.agent_pk)) setSelection([pc.agent_pk]);
    setMenu({
      x: e.clientX,
      y: e.clientY,
      items: [
        pc.locked
          ? { text: t("room.unlock"), disabled: !mine, onClick: () => void unlockMenu(pc) }
          : { text: t("room.lock"), disabled: !mine, onClick: () => show({ kind: "lock" }) },
        { text: t("room.message"), disabled: !mine, onClick: () => show({ kind: "message" }) },
        ...powerItems(),
      ],
    });
  };
  // The menu was built before the selection changed, so it takes the targets again.
  const unlockMenu = (pc: api.PcInfo) => {
    const list = selected.includes(pc.agent_pk) ? selected : [pc.agent_pk];
    return act(() => api.lockSet(list, { on: false, text: "" }));
  };

  const some = selected.length > 0;
  return (
    <main className="flex min-w-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-line bg-white px-6 py-3">
        <h1 className="min-w-0 truncate text-xl font-semibold">{room?.name}</h1>
        <span className="text-muted">
          {t("room.count", { online: pcs.filter((pc) => pc.online).length, total: pcs.length })}
        </span>
        <div className="ml-auto flex items-center gap-3">
          {mine && lesson.started_ms !== null && <Elapsed from={lesson.started_ms} />}
          <Button
            kind={mine ? "danger" : "primary"}
            disabled={working || busyRoom}
            onClick={() => void toggleLesson()}
          >
            {mine ? t("lesson.end") : t("lesson.start")}
          </Button>
        </div>
      </header>
      {busyRoom && (
        <p role="status" className="border-b border-line bg-warn/10 px-6 py-2 text-warn">
          {t("room.busy", { owner: lesson.owner_name ?? "" })}
        </p>
      )}
      <div role="toolbar" className="flex flex-wrap items-center gap-2 px-6 py-3">
        <Button kind="secondary" disabled={!mine} onClick={() => show({ kind: "lock" })}>
          {some ? t("room.lock") : t("room.lock_all")}
        </Button>
        <Button kind="secondary" disabled={!mine} onClick={() => void unlock()}>
          {some ? t("room.unlock") : t("room.unlock_all")}
        </Button>
        <Button kind="secondary" disabled={!mine} onClick={() => show({ kind: "message" })}>
          {t("room.message")}
        </Button>
        <Button
          kind="secondary"
          disabled={!mine}
          aria-haspopup="menu"
          onClick={(e) => {
            const rect = e.currentTarget.getBoundingClientRect();
            setMenu({ x: rect.left, y: rect.bottom + 4, items: powerItems() });
          }}
        >
          {t("power.menu")}
        </Button>
        {some && <span className="ml-2 text-muted">{t("room.selected", { count: selected.length })}</span>}
      </div>
      <div className="flex min-h-0 flex-1">
        <div
          className="min-w-0 flex-1 overflow-y-auto px-6 pt-1 pb-6"
          onClick={() => {
            setSelection([]);
            setOpened(undefined);
          }}
        >
          {pcs.length === 0 ? (
            <p className="max-w-prose pt-4 text-muted">{t("room.empty")}</p>
          ) : (
            <div className="grid grid-cols-[repeat(auto-fill,minmax(170px,1fr))] gap-3">
              {pcs.map((pc) => (
                <PcCard
                  key={pc.agent_pk}
                  pc={pc}
                  selected={selected.includes(pc.agent_pk)}
                  onClick={(e) => select(e, pc.agent_pk)}
                  onMenu={(e) => openMenu(e, pc)}
                />
              ))}
            </div>
          )}
        </div>
        {/* The key makes every panel start at its top. */}
        <aside
          key={openedPc?.agent_pk ?? ""}
          className="w-80 shrink-0 overflow-y-auto border-l border-line bg-white p-4"
        >
          {openedPc ? (
            <PcPanel key={openedPc.agent_pk} pc={openedPc} onClose={() => setOpened(undefined)} />
          ) : (
            current && <InternetPanel snapshot={current} act={act} />
          )}
        </aside>
      </div>

      {menu && <Menu {...menu} onClose={() => setMenu(undefined)} />}
      {dialog?.kind === "lock" && (
        <LockModal
          onSend={(text) => void act(() => api.lockSet(targets, { on: true, text }))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "message" && (
        <MessageModal
          onSend={(text, duration) => void act(() => api.msgSend(targets, text, duration))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "power" && (
        <PowerModal
          action={dialog.action}
          count={count}
          onSend={() => void act(() => api.powerSend(targets, dialog.action, POWER_DELAY_S))}
          onClose={() => setDialog(undefined)}
        />
      )}
    </main>
  );
}
