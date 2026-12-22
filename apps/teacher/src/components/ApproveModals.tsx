import { errorText, t, TextField } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { ConfirmModal } from "./ConfirmModal";

const TAIL_LEN = 8;

/** Asks for the end of the long code, which is shown only on the computer itself. */
export function DuplicateModal({ agent, name, onApproved, onClose }: {
  agent: api.AgentInfo;
  name: string;
  onApproved: () => void;
  onClose: () => void;
}) {
  const [tail, setTail] = useState("");
  const [error, setError] = useState<string>();
  const [working, setWorking] = useState(false);
  const approve = async () => {
    setWorking(true);
    try {
      await api.agentApprove(agent.agent_pk, name, tail);
      onApproved();
    } catch (e) {
      const { code, params } = api.toAppError(e);
      setError(code === "code_mismatch" ? t("pcs.code_mismatch") : errorText(code, params));
      setWorking(false);
    }
  };
  return (
    <ConfirmModal
      title={`${t("pcs.approve")}: ${name}`}
      action={t("pcs.approve")}
      disabled={working || tail.replace(/[-\s]/g, "").length !== TAIL_LEN}
      onConfirm={() => void approve()}
      onClose={onClose}
    >
      <p className="mb-3">{t("pcs.code_duplicate_confirm")}</p>
      <TextField
        label={t("pcs.code_tail")}
        value={tail}
        onChange={setTail}
        maxLength={12}
        error={error}
        autoFocus
      />
    </ConfirmModal>
  );
}

export function ApproveAllModal({ agents, onApprove, onClose }: {
  agents: api.AgentInfo[];
  onApprove: (pks: string[], prefix: string) => void;
  onClose: () => void;
}) {
  // The list stays as it was opened: a device that appears later is not approved unseen.
  const [list, setList] = useState(agents);
  const [prefix, setPrefix] = useState("PC");
  return (
    <ConfirmModal
      title={t("pcs.approve_all_title", { count: list.length })}
      action={t("pcs.approve_all")}
      disabled={list.length === 0 || prefix.trim() === ""}
      onConfirm={() => onApprove(list.map((a) => a.agent_pk), prefix.trim())}
      onClose={onClose}
    >
      <p className="mb-3">{t("pcs.approve_all_help")}</p>
      <TextField label={t("pcs.prefix")} value={prefix} onChange={setPrefix} maxLength={28} />
      <ul className="mt-3 divide-y divide-line">
        {list.map((a) => (
          <li key={a.agent_pk} className="flex items-center gap-3 py-1.5">
            <span className="font-mono">{a.code}</span>
            <span className="min-w-0 flex-1 truncate">{a.pc_name}</span>
            <span className="text-muted">{a.last_ip}</span>
            <button
              type="button"
              className="text-danger underline-offset-2 hover:underline"
              onClick={() => setList(list.filter((x) => x !== a))}
            >
              {t("pcs.exclude")}
            </button>
          </li>
        ))}
      </ul>
    </ConfirmModal>
  );
}
