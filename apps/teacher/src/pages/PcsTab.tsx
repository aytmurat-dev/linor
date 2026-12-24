import { Button, Card, t } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { ApproveAllModal, DuplicateModal } from "../components/ApproveModals";
import { ConfirmModal } from "../components/ConfirmModal";
import { NameModal } from "../components/NameModal";
import { PairModal } from "../components/PairModal";
import { ScanRanges } from "../components/ScanRanges";
import { reportResults, useStore } from "../store";

const REFRESH_MS = 2_000;
const HEAD = "py-1.5 pr-3 text-left text-xs font-normal text-muted";
const CELL = "py-1.5 pr-3 align-middle";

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
    <tr className={agent.code_duplicate ? "bg-danger/10 text-danger" : ""}>
      <td className={`${CELL} pl-2 font-mono text-base select-text`}>{agent.code}</td>
      <td className={CELL}>{agent.pc_name}</td>
      <td className={`${CELL} select-text`}>{agent.last_ip}</td>
      <td className={CELL}>{when(agent.first_seen_ms)}</td>
      <td className={CELL}>
        <input
          aria-label={t("pcs.name")}
          value={name}
          maxLength={32}
          placeholder="PC-01"
          onChange={(e) => setName(e.target.value)}
          className="w-32 rounded-md border border-line bg-white px-2 py-1 text-ink"
        />
      </td>
      <td className={`${CELL} whitespace-nowrap`}>
        <Button disabled={name.trim() === "" || working} onClick={() => void approve()}>
          {t("pcs.approve")}
        </Button>{" "}
        <Button kind="secondary" onClick={onReject}>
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

  const load = useCallback(async () => {
    try {
      setAgents(await api.agentList());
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
    <div className="space-y-4">
      <div className="flex items-start gap-4">
        <p className="flex-1 text-muted">{t("pcs.code_note")}</p>
        <Button disabled={rooms.length === 0} onClick={() => setDialog({ kind: "pair" })}>
          {t("pair.title")}
        </Button>
      </div>
      {agents.some((a) => a.code_duplicate) && (
        <p role="alert" className="rounded-md bg-danger/10 p-3 font-medium text-danger">
          {t("pcs.code_duplicate")}
        </p>
      )}
      {rooms.map(({ room_id, name: roomName }) => {
        const own = agents.filter((a) => a.room_id === room_id);
        const pending = own.filter((a) => a.state === "pending");
        const active = own.filter((a) => a.state === "active");
        const ignored = own.filter((a) => a.state === "ignored");
        const unique = pending.filter((a) => !a.code_duplicate);
        return (
          <Card key={room_id} title={roomName}>
            {pending.length + active.length === 0 && <p className="text-muted">{t("pcs.empty")}</p>}
            {pending.length > 0 && (
              <section className="mb-4">
                <div className="mb-1 flex items-center gap-3">
                  <h3 className="font-semibold">{t("pcs.pending")}</h3>
                  <Button
                    kind="secondary"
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
                      <th className={HEAD}>{t("pcs.first_seen")}</th>
                      <th className={HEAD}>{t("pcs.name")}</th>
                      <th />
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
                <h3 className="mb-1 font-semibold">{t("pcs.active")}</h3>
                <table className="w-full">
                  <thead>
                    <tr>
                      <th className={`${HEAD} pl-2`}>{t("pcs.name")}</th>
                      <th className={HEAD}>{t("pcs.state")}</th>
                      <th className={HEAD}>{t("pcs.ip")}</th>
                      <th className={HEAD}>{t("pcs.version")}</th>
                      <th className={HEAD}>{t("pcs.code")}</th>
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {active.map((agent) => (
                      <tr key={agent.agent_pk} className={agent.code_duplicate ? "bg-danger/10 text-danger" : ""}>
                        <td className={`${CELL} pl-2 font-medium`}>{agent.pc_name}</td>
                        <td className={CELL}>{agent.online ? t("pc.online") : t("pc.offline")}</td>
                        <td className={`${CELL} select-text`}>{agent.last_ip}</td>
                        <td className={CELL}>
                          {agent.agent_ver}
                          {agent.newer && <div className="text-sm text-warn">{t("pcs.newer")}</div>}
                        </td>
                        <td className={`${CELL} font-mono`}>{agent.code}</td>
                        <td className={`${CELL} text-right whitespace-nowrap`}>
                          <Button
                            kind="secondary"
                            disabled={!agent.online}
                            onClick={() => setDialog({ kind: "rename", agent })}
                          >
                            {t("pcs.rename")}
                          </Button>{" "}
                          <Button kind="secondary" onClick={() => setDialog({ kind: "remove", agent })}>
                            {t("pcs.remove")}
                          </Button>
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
                <summary className="cursor-pointer font-medium">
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
                        onClick={() => void change(() => api.agentRestore(a.agent_pk))}
                      >
                        {t("pcs.restore")}
                      </Button>
                    </li>
                  ))}
                </ul>
              </details>
            )}
          </Card>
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
    </div>
  );
}
