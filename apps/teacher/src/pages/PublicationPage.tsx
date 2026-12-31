import { Button, errorText, Note, t, Tag, type Tone } from "@linor/ui-kit";
import type { ReactNode } from "react";
import type { PcPolicyInfo, PolicyStatus } from "../api";
import { PageHead } from "../components/PageHead";
import { TD as CELL, TH as HEAD } from "../components/table";
import { whenText } from "../text";

type State = PcPolicyInfo["state"];

/** What needs attention is first. */
const ORDER: State[] = ["refused", "queued", "offline", "none", "current"];
const TONES: Record<State, Tone> = {
  refused: "red",
  queued: "yellow",
  offline: "grey",
  none: "grey",
  current: "green",
};
const DESKS: Record<State, string> = {
  refused: "bg-danger",
  queued: "bg-sun",
  offline: "border-[1.5px] border-green/60",
  none: "border-[1.5px] border-green/60",
  current: "bg-green",
};
const COUNTS = ["current", "queued", "refused", "offline"] as const;

function noteOf(pc: PcPolicyInfo): string {
  const parts = [
    pc.error !== null && `${errorText(pc.error)} (${pc.error})`,
    pc.lists.length > 0 &&
      t("policy.lists_waiting", { names: pc.lists.join(", ") }) +
        (pc.lists_error === null ? "" : `: ${errorText(pc.lists_error)}`),
    pc.state === "offline" && t(pc.serial === 0 ? "policy.pc_never" : "policy.pc_later"),
  ];
  return parts.filter(Boolean).join(" ");
}

function Choice({ title, text, disabled, onClick }: {
  title: string;
  text: string;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className="min-w-0 flex-1 basis-70 rounded-md border-[1.5px] border-ink bg-white px-4.5 py-4 text-left hover:bg-ground disabled:opacity-45"
    >
      <strong className="block">{title}</strong>
      <span className="text-[0.9375rem]">{text}</span>
    </button>
  );
}

/** Which computer of the room has the last rules, and what to do when somebody else changed them. */
export function PublicationPage({ room, status, working, select, onPublish, onAccept, onBack }: {
  /** Name. */
  room: string;
  status: PolicyStatus;
  working: boolean;
  select: ReactNode;
  onPublish: () => void;
  onAccept: () => void;
  onBack: () => void;
}) {
  const { pcs, foreign } = status;
  const rows = [...pcs].sort((a, b) => ORDER.indexOf(a.state) - ORDER.indexOf(b.state));
  const count = (state: State) => pcs.filter((pc) => pc.state === state).length;
  return (
    <>
      <PageHead
        title={t("policy.publication")}
        help={
          status.published_serial === 0 || status.published_ms === null
            ? t("policy.never", { room })
            : t("policy.serial", { room, serial: status.published_serial, when: whenText(status.published_ms) })
        }
      >
        <div className="flex flex-wrap items-end gap-2">
          {select}
          <Button kind="secondary" icon="back" onClick={onBack}>
            {t("policy.back")}
          </Button>
        </div>
      </PageHead>
      {foreign !== null && (
        <section role="alert" className="mb-8 rounded-lg bg-sun px-7 py-6">
          <h2 className="text-xl leading-tight font-extrabold">{t("policy.elsewhere_title")}</h2>
          <p className="mt-2 mb-4">
            {t(status.foreign_revoked ? "policy.foreign_revoked" : "policy.changed_elsewhere", {
              name: foreign,
              when: status.foreign_ms === null ? "" : ` (${whenText(status.foreign_ms)})`,
            })}
          </p>
          <div className="flex flex-wrap gap-3">
            {status.can_accept && (
              <Choice
                title={t("policy.elsewhere_accept")}
                text={t(status.changes > 0 ? "policy.elsewhere_lost" : "policy.elsewhere_help", {
                  count: status.changes,
                })}
                disabled={working}
                onClick={onAccept}
              />
            )}
            <Choice
              title={t("policy.elsewhere_publish")}
              text={t("policy.elsewhere_replace", { name: foreign })}
              disabled={working}
              onClick={onPublish}
            />
          </div>
        </section>
      )}
      {status.serial_jump && (
        <Note role="alert" className="mb-6">
          {t(status.has_org_key ? "policy.serial_jump" : "policy.serial_jump_deputy")}
        </Note>
      )}
      <div className="mb-7 flex flex-wrap items-center gap-x-9 gap-y-4">
        <div
          aria-hidden
          className="grid gap-2"
          style={{ gridTemplateColumns: `repeat(${Math.max(6, Math.ceil(pcs.length / 4))}, 1.875rem)` }}
        >
          {pcs.map((pc) => (
            <span key={pc.agent_pk} className={`h-5 rounded-[1px] ${DESKS[pc.state]}`} />
          ))}
        </div>
        <ul className="grid grid-cols-2 gap-x-8 gap-y-2 font-bold">
          {COUNTS.map((state) => (
            <li key={state} className="flex items-center gap-2.5">
              <span aria-hidden className={`h-3 w-4.5 rounded-[1px] ${DESKS[state]}`} />
              {t(`policy.count_${state}`, { count: count(state) })}
            </li>
          ))}
        </ul>
      </div>
      <table className="w-full tabular-nums">
        <thead>
          <tr>
            <th className={`${HEAD} pl-3`}>{t("pcs.name")}</th>
            <th className={HEAD}>{t("pcs.state")}</th>
            <th className={HEAD}>{t("policy.pc_serial")}</th>
            <th className={HEAD}>{t("policy.pc_note")}</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((pc) => (
            <tr key={pc.agent_pk}>
              <td className={`${CELL} pl-3 font-bold`}>{pc.pc_name}</td>
              <td className={CELL}>
                <Tag tone={TONES[pc.state]}>{t(`policy.pc_${pc.state}`)}</Tag>
              </td>
              <td className={CELL}>{pc.serial === 0 ? "–" : pc.serial}</td>
              <td className={CELL}>{noteOf(pc)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {status.serial_jump && status.has_org_key && (
        <Button kind="secondary" icon="refresh" className="mt-6" disabled={working} onClick={onPublish}>
          {t("policy.republish_key")}
        </Button>
      )}
    </>
  );
}
