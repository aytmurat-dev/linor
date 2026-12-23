import type { FailMode, GuardMode, GuardPolicy, LessonPolicy, LogsPolicy, MayAllow, YoutubeMode } from "@linor/proto";
import { Button, Card, errorText, t } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { CheckedField } from "../components/CheckedField";
import { ConfirmModal } from "../components/ConfirmModal";
import { RuleListEditor } from "../components/RuleListEditor";
import { SelectField } from "../components/SelectField";
import { flushDraft, saveSoon } from "../draft";
import { reportResults, useStore } from "../store";

const REFRESH_MS = 2_000;
const MAX_UPSTREAMS = 4;
const LISTS = ["hard", "block", "allow"] as const;
const HEAD = "py-1.5 pr-3 text-left text-xs font-normal text-muted";
const CELL = "py-1.5 pr-3 align-middle";

const IPV4 = /^((25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(?!$)|$)){4}$/;

function isAddress(text: string): boolean {
  if (!text.includes(":")) return IPV4.test(text);
  return /^[0-9a-f:.]+$/i.test(text) && URL.canParse(`http://[${text}]/`);
}

export function parseUpstream(text: string): string[] | undefined {
  const list = text.split(/[\s,;]+/).filter((s) => s !== "");
  return list.length <= MAX_UPSTREAMS && list.every(isAddress) ? list : undefined;
}

export function parseDays(text: string): number | undefined {
  const days = /^\d{1,3}$/.test(text.trim()) ? Number(text) : 0;
  return days >= 1 && days <= 365 ? days : undefined;
}

function Check({ label, on, onChange }: {
  label: string;
  on: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="flex items-center gap-2">
      <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} />
      {label}
    </label>
  );
}

function Warning({ text, onRepublish }: { text: string; onRepublish?: () => void }) {
  return (
    <div role="alert" className="flex items-center gap-4 rounded-md bg-warn/10 p-3 text-warn">
      <p className="flex-1 font-medium">{text}</p>
      {onRepublish && <Button onClick={onRepublish}>{t("policy.republish")}</Button>}
    </div>
  );
}

function PcTable({ pcs }: { pcs: api.PcPolicyInfo[] }) {
  return (
    <Card title={t("admin.tab_pcs")}>
      {pcs.length === 0 ? (
        <p className="text-muted">{t("pcs.empty")}</p>
      ) : (
        <table className="w-full">
          <thead>
            <tr>
              <th className={HEAD}>{t("pcs.name")}</th>
              <th className={HEAD}>{t("pcs.state")}</th>
              <th className={HEAD}>{t("policy.pc_serial")}</th>
            </tr>
          </thead>
          <tbody>
            {pcs.map((pc) => (
              <tr key={pc.agent_pk}>
                <td className={`${CELL} font-medium`}>{pc.pc_name}</td>
                <td className={`${CELL} ${pc.state === "refused" ? "text-danger" : ""}`}>
                  {t(`policy.pc_${pc.state}`)}
                  {pc.error !== null && `: ${errorText(pc.error)} (${pc.error})`}
                </td>
                <td className={CELL}>{pc.serial === 0 ? "-" : pc.serial}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </Card>
  );
}

function CopyModal({ rooms, onCopy, onClose }: {
  rooms: api.Room[];
  onCopy: (roomId: string) => void;
  onClose: () => void;
}) {
  const [from, setFrom] = useState(rooms[0]?.room_id ?? "");
  return (
    <ConfirmModal
      title={t("policy.copy")}
      action={t("policy.copy")}
      onConfirm={() => onCopy(from)}
      onClose={onClose}
    >
      <p className="mb-3">{t("policy.copy_help")}</p>
      <SelectField
        label={t("policy.copy_from")}
        value={from}
        onChange={setFrom}
        options={rooms.map((r) => ({ value: r.room_id, text: r.name }))}
      />
    </ConfirmModal>
  );
}

/** Rules of one room. */
export function PolicySheet({ roomId }: { roomId: string }) {
  const { rooms, run, notify } = useStore();
  const [draft, setDraft] = useState<api.PolicyDraft>();
  const [status, setStatus] = useState<api.PolicyStatus>();
  const [dirty, setDirty] = useState(false);
  const [copying, setCopying] = useState(false);
  const [working, setWorking] = useState(false);
  // Counts the changes: an older one that was saved does not end the newer one.
  const changes = useRef(0);

  const loadStatus = useCallback(async () => {
    try {
      setStatus(await api.policyStatus(roomId));
    } catch (e) {
      // The section closed itself; its event opens another page.
      if (api.toAppError(e).code !== "admin_locked") throw e;
    }
  }, [roomId]);
  const loadDraft = useCallback(async () => {
    await flushDraft();
    setDraft(await api.policyDraftGet(roomId));
    setDirty(false);
  }, [roomId]);
  useEffect(() => {
    void run(loadDraft);
    void loadStatus();
    const timer = setInterval(() => void loadStatus(), REFRESH_MS);
    return () => {
      clearInterval(timer);
      void run(flushDraft);
    };
  }, [run, loadDraft, loadStatus]);

  const change = (next: api.PolicyDraft) => {
    const id = ++changes.current;
    setDraft(next);
    setDirty(true);
    saveSoon(roomId, next, () => {
      void loadStatus().then(() => {
        if (changes.current === id) setDirty(false);
      });
    });
  };
  const publish = async () => {
    setWorking(true);
    await run(async () => {
      await flushDraft();
      const results = await api.policyPublish(roomId);
      notify(t("policy.published"));
      reportResults(results, (pk) => status?.pcs.find((p) => p.agent_pk === pk)?.pc_name ?? pk);
      await loadStatus();
    });
    setWorking(false);
  };
  const copy = (from: string) => {
    setCopying(false);
    void run(async () => {
      await flushDraft();
      await api.policyCopyFrom(roomId, from);
      await Promise.all([loadDraft(), loadStatus()]);
      notify(t("policy.copied"));
    });
  };

  if (draft === undefined || status === undefined) return null;
  const { guard, lesson, logs } = draft;
  const setGuard = (part: Partial<GuardPolicy>) => change({ ...draft, guard: { ...guard, ...part } });
  const setLesson = (part: Partial<LessonPolicy>) =>
    change({ ...draft, lesson: { ...lesson, ...part } });
  const setLogs = (part: Partial<LogsPolicy>) => change({ ...draft, logs: { ...logs, ...part } });
  const others = rooms.filter((r) => r.room_id !== roomId);
  const unpublished = dirty || status.unpublished;
  const republish = working ? undefined : () => void publish();

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-3">
        <Button disabled={!unpublished || working} onClick={() => void publish()}>
          {working ? t("common.wait") : t("policy.publish")}
        </Button>
        <Button kind="secondary" disabled={others.length === 0} onClick={() => setCopying(true)}>
          {t("policy.copy")}
        </Button>
        {status.published_serial > 0 && (
          <span className="text-muted">{t("policy.serial", { serial: status.published_serial })}</span>
        )}
        {unpublished && (
          <span className="rounded-full bg-warn/10 px-3 py-1 font-medium text-warn">
            {t("policy.unpublished")}
          </span>
        )}
      </div>
      {status.foreign !== null && (
        <Warning text={t("policy.foreign", { name: status.foreign })} onRepublish={republish} />
      )}
      {status.serial_jump && (
        <Warning
          text={t(status.has_org_key ? "policy.serial_jump" : "policy.serial_jump_deputy")}
          onRepublish={status.has_org_key ? republish : undefined}
        />
      )}

      <Card className="max-w-xl">
        <SelectField
          label={t("policy.mode")}
          value={guard.mode}
          onChange={(mode) => setGuard({ mode: mode as GuardMode })}
          options={[
            { value: "blocklist", text: t("policy.mode_blocklist") },
            { value: "allowlist", text: t("policy.mode_allowlist") },
          ]}
        />
      </Card>
      <section aria-label={t("policy.lists")} className="grid gap-4 lg:grid-cols-3">
        {LISTS.map((list) => (
          <RuleListEditor
            key={list}
            list={list}
            rules={guard[list]}
            onChange={(rules) => setGuard({ [list]: rules })}
          />
        ))}
      </section>
      <div className="grid gap-4 lg:grid-cols-2">
        <Card title={t("policy.search_section")}>
          <div className="space-y-3">
            <Check
              label={t("policy.safe_search")}
              on={guard.safe_search}
              onChange={(safe_search) => setGuard({ safe_search })}
            />
            <SelectField
              label={t("policy.youtube")}
              value={guard.youtube}
              onChange={(youtube) => setGuard({ youtube: youtube as YoutubeMode })}
              options={[
                { value: "off", text: t("policy.youtube_off") },
                { value: "moderate", text: t("policy.youtube_moderate") },
                { value: "strict", text: t("policy.youtube_strict") },
              ]}
            />
          </div>
        </Card>
        <Card title={t("policy.lesson")}>
          <div className="space-y-3">
            <SelectField
              label={t("policy.may_allow")}
              value={lesson.may_allow}
              onChange={(may_allow) => setLesson({ may_allow: may_allow as MayAllow })}
              options={[
                { value: "soft", text: t("policy.may_allow_soft") },
                { value: "none", text: t("policy.may_allow_none") },
              ]}
            />
            <Check
              label={t("policy.may_allowlist")}
              on={lesson.may_allowlist}
              onChange={(may_allowlist) => setLesson({ may_allowlist })}
            />
          </div>
        </Card>
        <Card title={t("policy.logs")}>
          <div className="space-y-3">
            <Check
              label={t("policy.logs_sites")}
              on={logs.sites}
              onChange={(sites) => setLogs({ sites })}
            />
            <Check label={t("policy.logs_apps")} on={logs.apps} onChange={(apps) => setLogs({ apps })} />
            <Check
              label={t("policy.logs_titles")}
              on={logs.titles}
              onChange={(titles) => setLogs({ titles })}
            />
            <CheckedField
              label={t("policy.logs_days")}
              error={t("policy.bad_retention")}
              value={logs.retention_days}
              format={String}
              parse={parseDays}
              onChange={(retention_days) => setLogs({ retention_days })}
              className="max-w-48"
            />
          </div>
        </Card>
        <Card title={t("policy.extra")}>
          <div className="space-y-3">
            <CheckedField
              label={t("policy.upstream")}
              hint={t("policy.upstream_help")}
              error={t("policy.bad_upstream")}
              value={guard.upstream}
              format={(list) => list.join(", ")}
              parse={parseUpstream}
              onChange={(upstream) => setGuard({ upstream })}
            />
            <SelectField
              label={t("policy.fail_mode")}
              value={guard.fail_mode}
              onChange={(fail_mode) => setGuard({ fail_mode: fail_mode as FailMode })}
              options={[
                { value: "closed", text: t("policy.fail_closed") },
                { value: "open", text: t("policy.fail_open") },
              ]}
            />
            <p className="text-xs text-muted">{t("policy.fail_mode_help")}</p>
          </div>
        </Card>
      </div>
      <PcTable pcs={status.pcs} />
      {copying && <CopyModal rooms={others} onCopy={copy} onClose={() => setCopying(false)} />}
    </div>
  );
}

export function PolicyTab() {
  const { rooms, selectedRoom } = useStore();
  const [chosen, setChosen] = useState(selectedRoom);
  const room = rooms.find((r) => r.room_id === chosen) ?? rooms[0];
  if (room === undefined) return <p className="text-muted">{t("policy.no_rooms")}</p>;
  return (
    <div className="space-y-4">
      <div className="max-w-xl">
        <SelectField
          label={t("policy.room")}
          value={room.room_id}
          onChange={setChosen}
          options={rooms.map((r) => ({ value: r.room_id, text: r.name }))}
        />
      </div>
      <PolicySheet key={room.room_id} roomId={room.room_id} />
    </div>
  );
}
