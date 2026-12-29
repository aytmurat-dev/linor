import type { AppsPolicy, BrowserPolicy, FailMode, FreezePolicy, GuardMode, GuardPolicy, LessonPolicy, LoginMode, LoginPolicy, LogsPolicy, MayAllow, OverlayType, YoutubeMode } from "@linor/proto";
import { Button, Card, Desks, errorText, Modal, Note, SelectField, t } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { BrowserCard } from "../components/BrowserCard";
import { CategoriesCard } from "../components/CategoriesCard";
import { Check } from "../components/Check";
import { CheckedField } from "../components/CheckedField";
import { ConfirmModal } from "../components/ConfirmModal";
import { LangField } from "../components/LangField";
import { PageHead } from "../components/PageHead";
import { ProgramsCard } from "../components/ProgramsCard";
import { Radios } from "../components/Radios";
import { RuleListEditor } from "../components/RuleListEditor";
import { TD as CELL, TH as HEAD } from "../components/table";
import { flushDraft, saveSoon } from "../draft";
import { LoadError, useLoad } from "../load";
import { reportResults, useStore } from "../store";

const REFRESH_MS = 2_000;
const MAX_UPSTREAMS = 4;
const LISTS = ["hard", "block", "allow"] as const;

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

/** Whole number from `min` to `max`. */
export function parseNumber(text: string, min: number, max: number): number | undefined {
  const n = /^\d{1,7}$/.test(text.trim()) ? Number(text) : -1;
  return n >= min && n <= max ? n : undefined;
}

const WEEKDAYS = [1, 2, 3, 4, 5, 6, 7] as const;
const HOURS = Array.from({ length: 24 }, (_, hour) => hour);
const MIN_OVERLAY_MB = 1024;
const MAX_OVERLAY_MB = 65_536;

function PercentField({ label, value, min, max, onChange }: {
  label: string;
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
}) {
  return (
    <CheckedField
      label={label}
      error={t("policy.bad_pct", { min, max })}
      value={value}
      format={String}
      parse={(text) => parseNumber(text, min, max)}
      onChange={onChange}
    />
  );
}

/** Settings of the freezing (3.7.4). */
function FreezeCard({ freeze, onChange }: {
  freeze: FreezePolicy;
  onChange: (part: Partial<FreezePolicy>) => void;
}) {
  const { maintenance } = freeze;
  const setMaintenance = (part: Partial<FreezePolicy["maintenance"]>) =>
    onChange({ maintenance: { ...maintenance, ...part } });
  return (
    <Card title={t("policy.freeze")}>
      <div className="grid gap-x-6 gap-y-3 lg:grid-cols-2">
        <SelectField
          label={t("policy.overlay_type")}
          value={freeze.overlay_type}
          onChange={(type) => onChange({ overlay_type: type as OverlayType })}
          options={[
            { value: "disk", text: t("policy.overlay_disk") },
            { value: "ram", text: t("policy.overlay_ram") },
          ]}
        />
        <CheckedField
          label={t("policy.overlay_mb")}
          hint={t("policy.overlay_help")}
          error={t("policy.bad_overlay_mb")}
          value={freeze.overlay_mb}
          format={String}
          parse={(text) => (text.trim() === "0" ? 0 : parseNumber(text, MIN_OVERLAY_MB, MAX_OVERLAY_MB))}
          onChange={(overlay_mb) => onChange({ overlay_mb })}
        />
        <PercentField
          label={t("policy.warn_pct")}
          value={freeze.warn_pct}
          min={1}
          max={freeze.crit_pct - 1}
          onChange={(warn_pct) => onChange({ warn_pct })}
        />
        <PercentField
          label={t("policy.crit_pct")}
          value={freeze.crit_pct}
          min={freeze.warn_pct + 1}
          max={99}
          onChange={(crit_pct) => onChange({ crit_pct })}
        />
        <div className="lg:col-span-2">
          <Check
            label={t("policy.maintenance")}
            on={maintenance.enabled}
            onChange={(enabled) => setMaintenance({ enabled })}
          />
        </div>
        {maintenance.enabled && (
          <>
            <SelectField
              label={t("policy.maint_day")}
              value={String(maintenance.weekday)}
              onChange={(day) => setMaintenance({ weekday: Number(day) })}
              options={WEEKDAYS.map((day) => ({ value: String(day), text: t(`policy.day_${day}`) }))}
            />
            <SelectField
              label={t("policy.maint_hour")}
              value={String(maintenance.hour)}
              onChange={(hour) => setMaintenance({ hour: Number(hour) })}
              options={HOURS.map((hour) => ({
                value: String(hour),
                text: `${String(hour).padStart(2, "0")}:00`,
              }))}
            />
          </>
        )}
      </div>
    </Card>
  );
}

function Warning({ text, danger = false, onRepublish }: {
  text: string;
  danger?: boolean;
  onRepublish?: () => void;
}) {
  return (
    <Note
      role="alert"
      tone={danger ? "red" : "yellow"}
      className="mb-4"
      action={onRepublish && <Button small onClick={onRepublish}>{t("policy.republish")}</Button>}
    >
      {text}
    </Note>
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
                <td className={`${CELL} font-bold`}>{pc.pc_name}</td>
                <td className={`${CELL} ${pc.state === "refused" ? "text-danger" : ""}`}>
                  {t(`policy.pc_${pc.state}`)}
                  {pc.error !== null && `: ${errorText(pc.error)} (${pc.error})`}
                  {pc.lists.length > 0 && (
                    <p className="text-xs text-warn">
                      {t("policy.lists_waiting", { names: pc.lists.join(", ") })}
                      {pc.lists_error !== null && `: ${errorText(pc.lists_error)}`}
                    </p>
                  )}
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
  const [options, setOptions] = useState<api.PolicyOptions>();
  const [broken, setBroken] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [copying, setCopying] = useState(false);
  const [working, setWorking] = useState(false);
  /** Another administrator was faster. */
  const [elsewhere, setElsewhere] = useState<{ name: string; canAccept: boolean }>();
  // Counts the changes: an older one that was saved does not end the newer one.
  const changes = useRef(0);

  const { load: loadStatus, failed } = useLoad(
    useCallback(async () => setStatus(await api.policyStatus(roomId)), [roomId]),
  );
  const loadOptions = useCallback(async () => setOptions(await api.policyOptions()), []);
  const loadDraft = useCallback(async () => {
    // A failure is shown; the change of another room must not leave this page empty.
    await run(flushDraft);
    setDraft(await api.policyDraftGet(roomId));
    setDirty(false);
  }, [run, roomId]);
  const loadAll = useCallback(() => {
    void Promise.all([run(loadDraft), run(loadOptions)]).then((ok) => setBroken(ok.includes(false)));
    void loadStatus();
  }, [run, loadDraft, loadOptions, loadStatus]);
  useEffect(() => {
    loadAll();
    const timer = setInterval(() => void loadStatus(), REFRESH_MS);
    return () => {
      clearInterval(timer);
      void run(flushDraft);
    };
  }, [run, loadAll, loadStatus]);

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
  const publish = async (force = false) => {
    setWorking(true);
    setElsewhere(undefined);
    await run(async () => {
      await flushDraft();
      let results;
      try {
        results = await api.policyPublish(roomId, force);
      } catch (e) {
        const { code, params } = api.toAppError(e);
        if (code !== "policy_changed_elsewhere") throw e;
        setElsewhere({ name: String(params.name), canAccept: params.can_accept === true });
        return;
      }
      notify(t("policy.published"));
      reportResults(results, (pk) => status?.pcs.find((p) => p.agent_pk === pk)?.pc_name ?? pk);
      await loadStatus();
    });
    setWorking(false);
  };
  const accept = () => {
    setElsewhere(undefined);
    void run(async () => {
      await api.policyAccept(roomId);
      await Promise.all([loadDraft(), loadStatus()]);
      notify(t("policy.accepted"));
    });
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

  // The reason is in a message.
  const problem = <LoadError text={failed ?? (broken ? "" : undefined)} onRetry={loadAll} />;
  if (draft === undefined || status === undefined || options === undefined) return problem;
  const { guard, lesson, logs } = draft;
  const setGuard = (part: Partial<GuardPolicy>) => change({ ...draft, guard: { ...guard, ...part } });
  const setLesson = (part: Partial<LessonPolicy>) =>
    change({ ...draft, lesson: { ...lesson, ...part } });
  const setLogs = (part: Partial<LogsPolicy>) => change({ ...draft, logs: { ...logs, ...part } });
  const setFreeze = (part: Partial<FreezePolicy>) =>
    change({ ...draft, freeze: { ...draft.freeze, ...part } });
  const setBrowser = (part: Partial<BrowserPolicy>) =>
    change({ ...draft, browser: { ...draft.browser, ...part } });
  const setApps = (part: Partial<AppsPolicy>) =>
    change({ ...draft, apps: { ...draft.apps, ...part } });
  const setLogin = (part: Partial<LoginPolicy>) =>
    change({ ...draft, login: { ...draft.login, ...part } });
  const others = rooms.filter((r) => r.room_id !== roomId);
  const unpublished = dirty || status.unpublished;
  const republish = working ? undefined : () => void publish();

  return (
    <>
      <div
        className={`mb-6 flex flex-wrap items-center gap-x-5 gap-y-3 rounded-lg px-5 py-3.5 ${unpublished ? "dark bg-ink text-white" : "bg-ground"}`}
      >
        <p className="min-w-0 flex-1 basis-60">
          {unpublished && <strong className="block">{t("policy.unpublished")}</strong>}
          {status.published_serial > 0 && (
            <span className="text-sm opacity-80">{t("policy.serial", { serial: status.published_serial })}</span>
          )}
        </p>
        {status.pcs.length > 0 && (
          <Desks
            on={status.pcs.map((pc) => pc.state === "current")}
            columns={Math.max(6, Math.ceil(status.pcs.length / 3))}
            label={t("internet.synced", {
              count: status.pcs.filter((pc) => pc.state === "current").length,
              total: status.pcs.length,
            })}
          />
        )}
        <Button kind="on" disabled={others.length === 0} onClick={() => setCopying(true)}>
          {t("policy.copy")}
        </Button>
        <Button
          kind={unpublished ? "secondary" : "primary"}
          disabled={!unpublished || working}
          onClick={() => void publish()}
        >
          {working ? t("common.wait") : t("policy.publish")}
        </Button>
      </div>
      {status.foreign !== null && (
        <Warning
          text={t(status.foreign_revoked ? "policy.foreign_revoked" : "policy.foreign", { name: status.foreign })}
          danger={status.foreign_revoked}
          onRepublish={republish}
        />
      )}
      {status.serial_jump && (
        <Warning
          text={t(status.has_org_key ? "policy.serial_jump" : "policy.serial_jump_deputy")}
          onRepublish={status.has_org_key ? republish : undefined}
        />
      )}
      {draft.apps.applocker === "off" && (
        <Note role="note" className="mb-6">
          {t("apps.applocker_off")}
        </Note>
      )}

      <Card title={t("policy.logs_sites")}>
        <Radios
          label={t("policy.mode")}
          value={guard.mode}
          onChange={(mode) => setGuard({ mode: mode as GuardMode })}
          options={[
            { value: "blocklist", text: t("policy.mode_blocklist") },
            { value: "allowlist", text: t("policy.mode_allowlist") },
          ]}
        />
        <section aria-label={t("policy.lists")} className="mt-7 grid gap-x-6 gap-y-8 xl:grid-cols-3">
          {LISTS.map((list) => (
            <RuleListEditor
              key={list}
              list={list}
              rules={guard[list]}
              onChange={(rules) => setGuard({ [list]: rules })}
            />
          ))}
        </section>
      </Card>
      <CategoriesCard
        lists={options.lists}
        categories={guard.categories}
        mayOpen={lesson.may_open_categories}
        onChange={(categories, may_open_categories) =>
          change({
            ...draft,
            guard: { ...guard, categories },
            lesson: { ...lesson, may_open_categories },
          })
        }
        onImported={() => void run(loadOptions)}
      />
      <ProgramsCard apps={draft.apps} applockerOk={options.applocker_ok} onChange={setApps} />
      <Card title={t("policy.search_section")}>
        <div className="space-y-3">
          <Check
            label={t("policy.safe_search")}
            on={guard.safe_search}
            onChange={(safe_search) => setGuard({ safe_search })}
          />
          <p className="text-xs text-muted">{t("policy.safe_search_help")}</p>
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
          <Check
            label={t("policy.may_dev_mode")}
            on={lesson.may_dev_mode}
            onChange={(may_dev_mode) => setLesson({ may_dev_mode })}
          />
        </div>
      </Card>
      <BrowserCard
        browser={draft.browser}
        ready={options.extension_ready}
        onChange={setBrowser}
      />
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
      <Card title={t("policy.login")}>
        <div className="space-y-3">
          <Radios
            label={t("policy.login_mode")}
            value={draft.login.mode}
            onChange={(mode) => setLogin({ mode: mode as LoginMode })}
            options={[
              { value: "off", text: t("policy.login_off") },
              { value: "seat", text: t("policy.login_seat") },
              { value: "pin", text: t("policy.login_pin") },
            ]}
          />
          <CheckedField
            label={t("policy.auto_logout")}
            hint={t("policy.auto_logout_help")}
            error={t("policy.bad_auto_logout")}
            value={draft.login.auto_logout_min}
            format={String}
            parse={(text) => parseNumber(text, 0, 240)}
            onChange={(auto_logout_min) => setLogin({ auto_logout_min })}
            className="max-w-48"
          />
        </div>
      </Card>
      <Card title={t("policy.extra")}>
        <div className="space-y-3">
          <LangField
            label={t("policy.lang")}
            value={draft.lang}
            onChange={(lang) => change({ ...draft, lang })}
          />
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
      <FreezeCard freeze={draft.freeze} onChange={setFreeze} />
      <PcTable pcs={status.pcs} />
      {elsewhere && (
        <Modal
          title={t("policy.elsewhere_title")}
          onClose={() => setElsewhere(undefined)}
          footer={
            <>
              <Button onClick={() => void publish(true)}>{t("policy.elsewhere_publish")}</Button>
              {elsewhere.canAccept && (
                <Button kind="secondary" onClick={accept}>
                  {t("policy.elsewhere_accept")}
                </Button>
              )}
            </>
          }
        >
          <p>{t("policy.changed_elsewhere", { name: elsewhere.name })}</p>
          {elsewhere.canAccept && <p className="mt-2 text-muted">{t("policy.elsewhere_help")}</p>}
        </Modal>
      )}
      {copying && <CopyModal rooms={others} onCopy={copy} onClose={() => setCopying(false)} />}
    </>
  );
}

export function PolicyTab() {
  const { rooms, selectedRoom } = useStore();
  const [chosen, setChosen] = useState(selectedRoom);
  const room = rooms.find((r) => r.room_id === chosen) ?? rooms[0];
  if (room === undefined) return <p className="text-muted">{t("policy.no_rooms")}</p>;
  return (
    <>
      <PageHead title={t("admin.tab_policy")} help={t("policy.help")}>
        <SelectField
          className="w-60"
          label={t("policy.room")}
          value={room.room_id}
          onChange={setChosen}
          options={rooms.map((r) => ({ value: r.room_id, text: r.name }))}
        />
      </PageHead>
      <PolicySheet key={room.room_id} roomId={room.room_id} />
    </>
  );
}
