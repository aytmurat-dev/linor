import { Button, IconButton, Note, t, Tag } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { ApproveAllModal, DuplicateModal } from "../components/ApproveModals";
import { ConfirmModal } from "../components/ConfirmModal";
import { NameModal } from "../components/NameModal";
import { PairModal } from "../components/PairModal";
import { PageHead } from "../components/PageHead";
import { ScanRanges } from "../components/ScanRanges";
import { TD as CELL, TH as HEAD } from "../components/table";
import { LoadError, useLoad } from "../load";
import { reportResults, useStore } from "../store";

const REFRESH_MS = 2_000;

type Dialog =
  | { kind: "pair" }
  | { kind: "duplicate"; agent: api.AgentInfo; name: string }
  | { kind: "all"; roomId: string; agents: api.AgentInfo[] }
  | { kind: "rename" | "remove"; agent: api.AgentInfo };

function when(ms: number | null): string {
  return ms === null ? "" : new Date(ms).toLocaleString("ru-RU", { dateStyle: "short", timeStyle: "short" });
}

export function PendingRow({ agent, onApprove, onReject }: {
  agent: api.AgentInfo;
  onApprove: (name: string) => Promise<unknown>;
  onReject: () => void;
}) {
  const [name, setName] = useState("");
  const [working, setWorking] = useState(false);
  const approve = async () => {
    setWorking(true);
    await onApprove(name.trim());
    setWorking(false);
  };
  return (
    <tr className={agent.code_duplicate ? "bg-danger-soft text-danger-strong" : ""}>
      <td className={`${CELL} pl-2 font-mono text-xl font-bold whitespace-nowrap select-text`}>{agent.code}</td>
      <td className={CELL}>{agent.pc_name}</td>
      <td className={`${CELL} select-text`}>{agent.last_ip}</td>
      <td className={`${CELL} max-lg:hidden`}>{when(agent.first_seen_ms)}</td>
      <td className={CELL}>
        <input
          aria-label={t("pcs.name")}
          value={name}
          maxLength={32}
          placeholder="PC-01"
          onChange={(e) => setName(e.target.value)}
          className="h-10 w-28 rounded-md border-[1.5px] border-field bg-white px-2.5 text-ink"
        />
      </td>
      <td className={`${CELL} lg:whitespace-nowrap`}>
        <Button small icon="check" disabled={name.trim() === "" || working} onClick={() => void approve()}>
          {t("pcs.approve")}
        </Button>{" "}
        <Button kind="secondary" small onClick={onReject}>
          {t("pcs.reject")}
        </Button>
      </td>
    </tr>
  );
}

export function PcsTab() {
  const { rooms, run, refresh, notify } = useStore();
  const [agents, setAgents] = useState<api.AgentInfo[]>([]);
  const [dialog, setDialog] = useState<Dialog>();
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
  const approveAll = (roomId: string, pks: string[], prefix: string) =>
    change(async () => {
      const results = await api.agentApproveAll(roomId, pks, prefix);
      reportResults(results, (pk) => agents.find((a) => a.agent_pk === pk)?.pc_name ?? pk);
    });

  return (
    <>
      <PageHead title={t("admin.tab_pcs")} help={t("pcs.code_note")}>
        <Button icon="plus" disabled={rooms.length === 0} onClick={() => setDialog({ kind: "pair" })}>
          {t("pair.title")}
        </Button>
      </PageHead>
      <LoadError text={failed} onRetry={() => void load()} />
      {agents.some((a) => a.code_duplicate) && (
        <Note tone="red" role="alert" className="mb-6">
          {t("pcs.code_duplicate")}
        </Note>
      )}
      {rooms.map(({ room_id, name: roomName }) => {
        const own = agents.filter((a) => a.room_id === room_id);
        const pending = own.filter((a) => a.state === "pending");
        const active = own.filter((a) => a.state === "active");
        const ignored = own.filter((a) => a.state === "ignored");
        const unique = pending.filter((a) => !a.code_duplicate);
        return (
          <section key={room_id} className="mb-10">
            <h2 className="mb-4 font-tall text-4xl leading-none font-extrabold">{roomName}</h2>
            {pending.length + active.length === 0 && <p className="text-muted">{t("pcs.empty")}</p>}
            {pending.length > 0 && (
              <section className="mb-7 rounded-lg bg-sun-soft px-5 pt-4 pb-2">
                <div className="mb-3 flex items-center justify-between gap-3">
                  <h3 className="text-lg font-extrabold">{`${t("pcs.pending")}: ${pending.length}`}</h3>
                  <Button
                    kind="secondary"
                    small
                    disabled={unique.length === 0}
                    onClick={() => setDialog({ kind: "all", roomId: room_id, agents: unique })}
                  >
                    {t("pcs.approve_all")}
                  </Button>
                </div>
                <table className="w-full">
                  <thead>
                    <tr>
                      <th className={`${HEAD} pl-2`}>{t("pcs.code")}</th>
                      <th className={HEAD}>{t("pcs.windows_name")}</th>
                      <th className={HEAD}>{t("pcs.ip")}</th>
                      <th className={`${HEAD} max-lg:hidden`}>{t("pcs.first_seen")}</th>
                      <th className={HEAD}>{t("pcs.name")}</th>
                      <th className={HEAD} />
                    </tr>
                  </thead>
                  <tbody>
                    {pending.map((agent) => (
                      <PendingRow
                        key={agent.agent_pk}
                        agent={agent}
                        onApprove={(name) => approve(agent, name)}
                        onReject={() => void change(() => api.agentReject(agent.agent_pk))}
                      />
                    ))}
                  </tbody>
                </table>
              </section>
            )}
            {active.length > 0 && (
              <section>
                <h3 className="mb-3 text-lg font-extrabold">{`${t("pcs.active")}: ${active.length}`}</h3>
                <table className="w-full">
                  <thead>
                    <tr>
                      <th className={`${HEAD} pl-2`}>{t("pcs.name")}</th>
                      <th className={HEAD}>{t("pcs.state")}</th>
                      <th className={HEAD}>{t("pcs.ip")}</th>
                      <th className={HEAD}>{t("pcs.version")}</th>
                      <th className={HEAD}>{t("pcs.code")}</th>
                      <th className={HEAD} />
                    </tr>
                  </thead>
                  <tbody>
                    {active.map((agent) => (
                      <tr key={agent.agent_pk} className={agent.code_duplicate ? "bg-danger-soft text-danger-strong" : ""}>
                        <td className={`${CELL} pl-2 font-bold`}>{agent.pc_name}</td>
                        <td className={CELL}>
                          <Tag tone={agent.online ? "green" : "grey"}>{t(agent.online ? "pc.online" : "pc.offline")}</Tag>
                        </td>
                        <td className={`${CELL} select-text`}>{agent.last_ip}</td>
                        <td className={CELL}>
                          {agent.agent_ver}
                          {agent.newer && <div className="text-sm text-warn">{t("pcs.newer")}</div>}
                        </td>
                        <td className={`${CELL} font-mono`}>{agent.code}</td>
                        <td className={`${CELL} text-right whitespace-nowrap`}>
                          <IconButton
                            icon="edit"
                            label={t("pcs.rename")}
                            disabled={!agent.online}
                            onClick={() => setDialog({ kind: "rename", agent })}
                          />
                          <IconButton
                            icon="trash"
                            label={t("pcs.remove")}
                            onClick={() => setDialog({ kind: "remove", agent })}
                          />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            )}
            <ScanRanges roomId={room_id} />
            {ignored.length > 0 && (
              <details className="mt-4 border-t border-line pt-3">
                <summary className="cursor-pointer font-bold">
                  {t("pcs.ignored")} ({ignored.length})
                </summary>
                <ul>
                  {ignored.map((a) => (
                    <li key={a.agent_pk} className="flex items-center gap-3 py-1.5">
                      <span className="font-mono">{a.code}</span>
                      <span>{a.pc_name}</span>
                      <span className="text-muted">{a.last_ip}</span>
                      <Button
                        kind="secondary"
                        small
                        onClick={() => void change(() => api.agentRestore(a.agent_pk))}
                      >
                        {t("pcs.restore")}
                      </Button>
                    </li>
                  ))}
                </ul>
              </details>
            )}
          </section>
        );
      })}

      {dialog?.kind === "pair" && <PairModal onClose={close} />}
      {dialog?.kind === "duplicate" && (
        <DuplicateModal
          agent={dialog.agent}
          name={dialog.name}
          onApproved={() => void change(() => Promise.resolve())}
          onClose={close}
        />
      )}
      {dialog?.kind === "all" && (
        <ApproveAllModal
          agents={dialog.agents}
          onApprove={(pks, prefix) => void approveAll(dialog.roomId, pks, prefix)}
          onClose={close}
        />
      )}
      {dialog?.kind === "rename" && (
        <NameModal
          title={t("pcs.rename")}
          label={t("pcs.name")}
          initial={dialog.agent.pc_name}
          max={32}
          onSave={(name) => void change(() => api.agentRename(dialog.agent.agent_pk, name))}
          onClose={close}
        />
      )}
      {dialog?.kind === "remove" && (
        <ConfirmModal
          title={t("pcs.remove")}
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
          <p>{t("pcs.remove_confirm", { name: dialog.agent.pc_name })}</p>
        </ConfirmModal>
      )}
    </>
  );
}
