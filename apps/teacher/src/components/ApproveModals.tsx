import { Button, errorText, Note, t, TextField } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { PageHead } from "./PageHead";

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
      title={t("pcs.duplicate_title")}
      action={t("pcs.approve")}
      disabled={working || tail.replace(/[-\s]/g, "").length !== TAIL_LEN}
      onConfirm={() => void approve()}
      onClose={onClose}
    >
      <p className="mb-3">{t("pcs.code_duplicate_confirm")}</p>
      <p className="mb-3 font-mono text-xl font-bold">{`${agent.code}-????-????`}</p>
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

const byIp = (a: api.AgentInfo, b: api.AgentInfo) => {
  const key = (x: api.AgentInfo) => (x.last_ip ?? "999").split(".").map((n) => n.padStart(3, "0")).join(".");
  return key(a).localeCompare(key(b));
};

/** The next names of the room, as the program gives them: `PC-01`, `PC-02` and so on. */
export function freeNames(own: api.AgentInfo[], count: number, prefix = "PC"): string[] {
  const used = new Set(own.filter((a) => a.state === "active").map((a) => a.pc_name.toLowerCase()));
  const names: string[] = [];
  for (let n = 1; names.length < count; n++) {
    const name = `${prefix}-${String(n).padStart(2, "0")}`;
    if (!used.has(name.toLowerCase())) names.push(name);
  }
  return names;
}

/** All waiting computers of a room at once, instead of the list of the computers. */
export function ApprovePage({ agents, onApprove, onDuplicate, onClose }: {
  /** Every computer of the room. */
  agents: api.AgentInfo[];
  onApprove: (pks: string[], prefix: string) => void;
  onDuplicate: (agent: api.AgentInfo, name: string) => void;
  onClose: () => void;
}) {
  const working = useStore((s) => s.unlocking !== null);
  // The list stays as it was opened: a device that appears later is not approved unseen.
  const [list] = useState(() => agents.filter((a) => a.state === "pending").sort(byIp));
  const [off, setOff] = useState<string[]>([]);
  const [prefix, setPrefix] = useState("PC");
  const chosen = list.filter((a) => !a.code_duplicate && !off.includes(a.agent_pk));
  const twice = list.filter((a) => a.code_duplicate && agents.some((x) => x.agent_pk === a.agent_pk && x.state === "pending"));
  const names = freeNames(agents, chosen.length + 1, prefix.trim());
  return (
    <>
      <PageHead title={t("pcs.approve_all_title", { count: chosen.length })} help={t("pcs.approve_all_help")}>
        <TextField className="w-28" label={t("pcs.prefix")} value={prefix} onChange={setPrefix} maxLength={28} />
      </PageHead>
      {twice.length > 0 && (
        <Note
          tone="red"
          role="alert"
          className="mb-5"
          action={twice.map((a) => (
            <Button key={a.agent_pk} small kind="secondary" onClick={() => onDuplicate(a, names[0] ?? "")}>
              {t("pcs.check", { ip: a.last_ip ?? a.pc_name })}
            </Button>
          ))}
        >
          <strong>{t("pcs.code_duplicate")}</strong>{" "}
          <span className="font-normal">{t("pcs.code_duplicate_text", { code: twice[0]?.code ?? "" })}</span>
        </Note>
      )}
      <ul className="border-t border-line">
        {list.map((a) => {
          const at = chosen.indexOf(a);
          return (
            <li key={a.agent_pk} className={`border-b border-line ${at < 0 ? "text-muted" : ""}`}>
              <label className="flex min-h-13.5 flex-wrap items-center gap-x-4 py-2">
                <input
                  type="checkbox"
                  className="shrink-0"
                  aria-label={a.pc_name}
                  checked={at >= 0}
                  disabled={a.code_duplicate}
                  onChange={(e) =>
                    setOff(e.target.checked ? off.filter((pk) => pk !== a.agent_pk) : [...off, a.agent_pk])
                  }
                />
                <strong className="w-24 truncate font-tall text-3xl leading-none font-extrabold">{names[at]}</strong>
                <span className={`min-w-64 flex-2 font-mono text-lg font-bold ${a.code_duplicate ? "text-danger" : ""}`}>{a.code}</span>
                <span className="min-w-32 flex-1">{a.last_ip}</span>
                <span className="min-w-32 flex-1 truncate text-muted">{a.pc_name}</span>
              </label>
            </li>
          );
        })}
      </ul>
      <div className="mt-6 flex flex-wrap items-center gap-2">
        <Button
          icon="check"
          disabled={working || chosen.length === 0 || prefix.trim() === ""}
          onClick={() => onApprove(chosen.map((a) => a.agent_pk), prefix.trim())}
        >
          {t("pcs.approve_count", { count: chosen.length })}
        </Button>
        <Button kind="secondary" onClick={onClose}>
          {t("common.back")}
        </Button>
        <span className="ml-2 text-muted">{t("pcs.approve_order")}</span>
      </div>
    </>
  );
}
