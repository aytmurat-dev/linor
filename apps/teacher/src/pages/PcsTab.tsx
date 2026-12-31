import { Button, IconButton, Note, t, Tag } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { ApprovePage, DuplicateModal, freeNames } from "../components/ApproveModals";
import { ConfirmModal } from "../components/ConfirmModal";
import { NameModal } from "../components/NameModal";
import { Empty, PageHead, RoomSelect, useRoomChoice } from "../components/PageHead";
import { PairPanel } from "../components/PairPanel";
import { PackageModal } from "../components/RoomPackage";
import { ScanRanges } from "../components/ScanRanges";
import { TD as CELL, TH as HEAD } from "../components/table";
import { LoadError, useLoad } from "../load";
import { reportResults, useStore } from "../store";
import { whenText } from "../text";

const REFRESH_MS = 2_000;

type Dialog =
  | { kind: "package" }
  | { kind: "duplicate"; agent: api.AgentInfo; name: string }
  | { kind: "rename" | "remove"; agent: api.AgentInfo };

/** A computer that nobody has approved yet: its code is compared with its screen. */
function PendingRow({ agent, free, onApprove, onReject }: {
  agent: api.AgentInfo;
  /** The next free name of the room. */
  free: string;
  onApprove: (name: string) => Promise<unknown>;
  onReject: () => void;
}) {
  const [name, setName] = useState(free);
  const [working, setWorking] = useState(false);
  const approve = async () => {
    setWorking(true);
    await onApprove(name.trim());
    setWorking(false);
  };
  return (
    <li className="flex flex-wrap items-center gap-x-4 gap-y-2 border-t border-warn/25 py-2.5">
      <strong
        className={`min-w-64 flex-2 font-mono text-xl whitespace-nowrap select-text ${agent.code_duplicate ? "text-danger" : ""}`}
      >
        {agent.code}
      </strong>
      <span className="min-w-36 flex-1 text-sm select-text">
        {agent.pc_name}
        <br />
        {agent.last_ip}
      </span>
      <input
        aria-label={t("pcs.name_for", { name: agent.pc_name })}
        value={name}
        maxLength={32}
        onChange={(e) => setName(e.target.value)}
        className="h-11 w-26 rounded-md border-[1.5px] border-field bg-white px-2.5"
      />
      <Button icon="check" disabled={name.trim() === "" || working} onClick={() => void approve()}>
        {t("pcs.approve_same")}
      </Button>
      <Button kind="secondary" onClick={onReject}>
        {t("pcs.reject")}
      </Button>
    </li>
  );
}

function StateTag({ agent }: { agent: api.AgentInfo }) {
  if (!agent.online) return <Tag>{t("pc.offline")}</Tag>;
  return agent.old_rules ? <Tag tone="yellow">{t("pcs.old_rules")}</Tag> : <Tag tone="green">{t("pc.online")}</Tag>;
}

export function PcsTab() {
  const { run, refresh, notify } = useStore();
  const { rooms, room, setRoomId } = useRoomChoice();
  const [agents, setAgents] = useState<api.AgentInfo[]>();
  const [dialog, setDialog] = useState<Dialog>();
  const [pairing, setPairing] = useState(false);
  const [approving, setApproving] = useState(false);
  const close = () => setDialog(undefined);

  const { load, failed } = useLoad(useCallback(async () => setAgents(await api.agentList()), []));
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), REFRESH_MS);
    return () => clearInterval(timer);
  }, [load]);

  const change = (action: () => Promise<unknown>) => {
    close();
    return run(async () => {
      await action();
      await Promise.all([load(), refresh()]);
    });
  };
  const approve = (agent: api.AgentInfo, name: string): Promise<unknown> => {
    if (agent.code_duplicate) {
      setDialog({ kind: "duplicate", agent, name });
      return Promise.resolve();
    }
    return change(() => api.agentApprove(agent.agent_pk, name, null));
  };
  const own = (agents ?? []).filter((a) => a.room_id === room?.room_id);
  const waiting = (roomId: string) => (agents ?? []).filter((a) => a.room_id === roomId && a.state === "pending");
  const pending = room ? waiting(room.room_id) : [];
  const active = own.filter((a) => a.state === "active");
  const ignored = own.filter((a) => a.state === "ignored");
  const free = freeNames(own, pending.length);
  const twice = own.find((a) => a.code_duplicate);

  const dialogs = (
    <>
      {dialog?.kind === "package" && room && <PackageModal room={room} onClose={close} />}
      {dialog?.kind === "duplicate" && (
        <DuplicateModal
          agent={dialog.agent}
          name={dialog.name}
          onApproved={() => void change(() => Promise.resolve())}
          onClose={close}
        />
      )}
      {dialog?.kind === "rename" && (
        <NameModal
          title={t("pcs.rename_title", { name: dialog.agent.pc_name })}
          label={t("pcs.name")}
          hint={t("pcs.name_hint")}
          initial={dialog.agent.pc_name}
          max={32}
          onSave={(name) => void change(() => api.agentRename(dialog.agent.agent_pk, name))}
          onClose={close}
        />
      )}
      {dialog?.kind === "remove" && (
        <ConfirmModal
          title={t("pcs.remove_title", { name: dialog.agent.pc_name })}
          action={t("pcs.remove")}
          danger
          onConfirm={() => {
            const { agent_pk, pc_name } = dialog.agent;
            void change(async () => {
              const unpaired = await api.agentRemove(agent_pk);
              if (!unpaired) notify(t("pcs.remove_offline", { name: pc_name }), "error");
            });
          }}
          onClose={close}
        >
          <p>{t("pcs.remove_text")}</p>
          <Note icon="snow" role="note" className="mt-3">
            {t("pcs.remove_frozen")}
          </Note>
        </ConfirmModal>
      )}
    </>
  );

  if (approving && room)
    return (
      <>
        <ApprovePage
          agents={own}
          onApprove={(pks, prefix) =>
            void change(async () => {
              const results = await api.agentApproveAll(room.room_id, pks, prefix);
              reportResults(results, (pk) => own.find((a) => a.agent_pk === pk)?.pc_name ?? pk);
            }).then((done) => done && setApproving(false))
          }
          onDuplicate={(agent, name) => setDialog({ kind: "duplicate", agent, name })}
          onClose={() => setApproving(false)}
        />
        {dialogs}
      </>
    );

  return (
    <>
      <PageHead title={t("admin.tab_pcs")}>
        {room && (
          <>
            <RoomSelect
              value={room.room_id}
              onChange={setRoomId}
              note={(id) => {
                const count = waiting(id).length;
                return count > 0 && id !== room.room_id ? ` (${t("pcs.waiting", { count })})` : "";
              }}
            />
            <Button icon="plus" aria-expanded={pairing} onClick={() => setPairing(!pairing)}>
              {t("pair.title")}
            </Button>
          </>
        )}
      </PageHead>
      <LoadError text={failed} onRetry={() => void load()} />
      {rooms.length === 0 && <Empty icon="room" title={t("rooms.empty_title")} text={t("rooms.empty_text")} />}
      {pairing && room && <PairPanel key={room.room_id} roomId={room.room_id} onClose={() => setPairing(false)} />}
      {twice && (
        <Note tone="red" role="alert" className="mb-5">
          <strong>{t("pcs.code_duplicate")}</strong>{" "}
          <span className="font-normal">{t("pcs.code_duplicate_text", { code: twice.code })}</span>
        </Note>
      )}
      {pending.length > 0 && (
        <section className="mb-7 rounded-lg bg-sun-soft px-5 pt-4 pb-1.5">
          <div className="mb-3 flex flex-wrap items-center gap-x-4 gap-y-2">
            <h2 className="text-lg font-extrabold">{`${t("pcs.pending")}: ${pending.length}`}</h2>
            <p className="min-w-0 flex-1 basis-70">{t("pcs.code_note")}</p>
            <Button kind="secondary" small onClick={() => setApproving(true)}>
              {t("pcs.approve_all")}
            </Button>
          </div>
          <ul>
            {pending.map((agent, i) => (
              <PendingRow
                key={agent.agent_pk}
                agent={agent}
                free={free[i] ?? ""}
                onApprove={(name) => approve(agent, name)}
                onReject={() => void change(() => api.agentReject(agent.agent_pk))}
              />
            ))}
          </ul>
        </section>
      )}
      {agents && room && pending.length + active.length === 0 && (
        <Empty icon="apps" title={t("pcs.empty_title")} text={t("pcs.empty_text")}>
          <Button icon="plus" onClick={() => setPairing(true)}>
            {t("pair.title")}
          </Button>
          <Button kind="secondary" icon="usb" onClick={() => setDialog({ kind: "package" })}>
            {t("rooms.export")}
          </Button>
        </Empty>
      )}
      {active.length > 0 && (
        <section>
          <h2 className="mb-3 text-lg font-extrabold">{`${t("pcs.active")}: ${active.length}`}</h2>
          <table className="w-full tabular-nums">
            <thead>
              <tr>
                <th className={`${HEAD} pl-2`}>{t("pcs.name")}</th>
                <th className={HEAD}>{t("pcs.state")}</th>
                <th className={HEAD}>{t("pcs.ip")}</th>
                <th className={HEAD}>{t("pcs.version")}</th>
                <th className={`${HEAD} max-md:hidden`}>{t("pcs.last_seen")}</th>
                <th className={HEAD} />
              </tr>
            </thead>
            <tbody>
              {active.map((agent) => (
                <tr key={agent.agent_pk} className={agent.code_duplicate ? "bg-danger-soft text-danger-strong" : ""}>
                  <td className={`${CELL} pl-2 font-bold`} title={`${t("pcs.code")}: ${agent.code}`}>
                    {agent.pc_name}
                  </td>
                  <td className={CELL}>
                    <StateTag agent={agent} />
                  </td>
                  <td className={`${CELL} select-text`}>{agent.last_ip}</td>
                  <td className={CELL}>
                    {agent.agent_ver}
                    {agent.newer && <div className="text-sm text-warn">{t("pcs.newer")}</div>}
                  </td>
                  <td className={`${CELL} max-md:hidden`}>
                    {agent.online ? t("pcs.now") : agent.last_seen_ms === null ? "–" : whenText(agent.last_seen_ms)}
                  </td>
                  <td className={`${CELL} text-right whitespace-nowrap`}>
                    <IconButton
                      icon="edit"
                      label={`${agent.pc_name}: ${t("pcs.rename")}`}
                      disabled={!agent.online}
                      onClick={() => setDialog({ kind: "rename", agent })}
                    />
                    <IconButton
                      icon="trash"
                      label={`${agent.pc_name}: ${t("pcs.remove")}`}
                      onClick={() => setDialog({ kind: "remove", agent })}
                    />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
      {room && (
        <div className="mt-8 grid gap-x-8 gap-y-7 md:grid-cols-[1.2fr_1fr]">
          <ScanRanges key={room.room_id} roomId={room.room_id} />
          {ignored.length > 0 && (
            <section>
              <h2 className="mb-2 text-lg font-extrabold">{t("pcs.ignored", { count: ignored.length })}</h2>
              <ul className="border-t border-line">
                {ignored.map((a) => (
                  <li key={a.agent_pk} className="flex items-center gap-3 border-b border-line py-2">
                    <span className="min-w-0 flex-1 text-[0.9375rem]">
                      <strong className="block truncate">{a.pc_name}</strong>
                      <span className="text-muted">{[a.last_ip, a.code].filter(Boolean).join(" · ")}</span>
                    </span>
                    <Button kind="secondary" small onClick={() => void change(() => api.agentRestore(a.agent_pk))}>
                      {t("pcs.restore")}
                    </Button>
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
      )}
      {dialogs}
    </>
  );
}
