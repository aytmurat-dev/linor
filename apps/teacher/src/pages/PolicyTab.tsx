import type { AppsPolicy, BrowserPolicy, FreezePolicy, GuardMode, GuardPolicy, LessonPolicy, LockPolicy, LoginMode, LoginPolicy, LogsPolicy, OverlayType, WindowsPolicy, YoutubeMode } from "@linor/proto";
import { Button, Card, Desks, Note, SelectField, t } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import * as api from "../api";
import { BrowserCard } from "../components/BrowserCard";
import { CategoriesCard } from "../components/CategoriesCard";
import { Check } from "../components/Check";
import { CheckedField } from "../components/CheckedField";
import { ConfirmModal } from "../components/ConfirmModal";
import { LangField } from "../components/LangField";
import { LockCard } from "../components/LockCard";
import { Empty, PageHead, RoomSelect, useRoomChoice } from "../components/PageHead";
import { ProgramsCard } from "../components/ProgramsCard";
import { Radios } from "../components/Radios";
import { LISTS, RuleImport, RuleListEditor } from "../components/RuleListEditor";
import { WindowsCard } from "../components/WindowsCard";
import { flushDraft, saveSoon } from "../draft";
import { LoadError, useLoad } from "../load";
import { reportResults, useStore } from "../store";
import { PublicationPage } from "./PublicationPage";

const REFRESH_MS = 2_000;
const MAX_UPSTREAMS = 4;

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

/** What a school rarely changes: the network, the memory of the freezing (3.7.4), the updates. */
function TechnicalCard({ guard, freeze, onGuard, onFreeze }: {
  guard: GuardPolicy;
  freeze: FreezePolicy;
  onGuard: (part: Partial<GuardPolicy>) => void;
  onFreeze: (part: Partial<FreezePolicy>) => void;
}) {
  const { maintenance } = freeze;
  const setMaintenance = (part: Partial<FreezePolicy["maintenance"]>) =>
    onFreeze({ maintenance: { ...maintenance, ...part } });
  return (
    <details className="border-t border-line py-6">
      <summary className="cursor-pointer text-xl leading-tight font-extrabold">{t("policy.technical")}</summary>
      <div className="mt-5 max-w-3xl space-y-5">
        <Check
          label={t("policy.fail_mode")}
          help={t("policy.fail_mode_help")}
          on={guard.fail_mode === "closed"}
          onChange={(on) => onGuard({ fail_mode: on ? "closed" : "open" })}
        />
        <div className="grid gap-x-5 gap-y-4 sm:grid-cols-2 lg:grid-cols-3">
          <CheckedField
            label={t("policy.upstream")}
            placeholder={t("policy.upstream_own")}
            error={t("policy.bad_upstream")}
            value={guard.upstream}
            format={(list) => list.join(", ")}
            parse={parseUpstream}
            onChange={(upstream) => onGuard({ upstream })}
          />
          <CheckedField
            label={t("policy.overlay_mb")}
            hint={t("policy.overlay_help")}
            error={t("policy.bad_overlay_mb")}
            value={freeze.overlay_mb}
            format={String}
            parse={(text) => (text.trim() === "0" ? 0 : parseNumber(text, MIN_OVERLAY_MB, MAX_OVERLAY_MB))}
            onChange={(overlay_mb) => onFreeze({ overlay_mb })}
          />
          <SelectField
            label={t("policy.overlay_type")}
            value={freeze.overlay_type}
            onChange={(type) => onFreeze({ overlay_type: type as OverlayType })}
            options={[
              { value: "disk", text: t("policy.overlay_disk") },
              { value: "ram", text: t("policy.overlay_ram") },
            ]}
          />
          <PercentField
            label={t("policy.warn_pct")}
            value={freeze.warn_pct}
            min={1}
            max={freeze.crit_pct - 1}
            onChange={(warn_pct) => onFreeze({ warn_pct })}
          />
          <PercentField
            label={t("policy.crit_pct")}
            value={freeze.crit_pct}
            min={freeze.warn_pct + 1}
            max={99}
            onChange={(crit_pct) => onFreeze({ crit_pct })}
          />
        </div>
        <Check
          label={t("policy.maintenance")}
          on={maintenance.enabled}
          onChange={(enabled) => setMaintenance({ enabled })}
        />
        {maintenance.enabled && (
          <div className="flex flex-wrap gap-5">
            <SelectField
              className="w-46"
              label={t("policy.maint_day")}
              value={String(maintenance.weekday)}
              onChange={(day) => setMaintenance({ weekday: Number(day) })}
              options={WEEKDAYS.map((day) => ({ value: String(day), text: t(`policy.day_${day}`) }))}
            />
            <SelectField
              className="w-35"
              label={t("policy.maint_hour")}
              value={String(maintenance.hour)}
              onChange={(hour) => setMaintenance({ hour: Number(hour) })}
              options={HOURS.map((hour) => ({
                value: String(hour),
                text: `${String(hour).padStart(2, "0")}:00`,
              }))}
            />
          </div>
        )}
      </div>
    </details>
  );
}

function CopyModal({ name, rooms, onCopy, onClose }: {
  /** Of the room that is changed. */
  name: string;
  rooms: api.Room[];
  onCopy: (roomId: string) => void;
  onClose: () => void;
}) {
  const [from, setFrom] = useState(rooms[0]?.room_id ?? "");
  return (
    <ConfirmModal
      title={t("policy.copy")}
      action={t("policy.copy_do")}
      onConfirm={() => onCopy(from)}
      onClose={onClose}
    >
      <SelectField
        label={t("policy.copy_from")}
        value={from}
        onChange={setFrom}
        options={rooms.map((r) => ({ value: r.room_id, text: r.name }))}
      />
      <p className="mt-3">{t("policy.copy_help", { name })}</p>
    </ConfirmModal>
  );
}

/** Rules of one room. */
function PolicySheet({ roomId, select }: { roomId: string; select: ReactNode }) {
  const { rooms, run, notify } = useStore();
  const [draft, setDraft] = useState<api.PolicyDraft>();
  const [status, setStatus] = useState<api.PolicyStatus>();
  const [options, setOptions] = useState<api.PolicyOptions>();
  const [broken, setBroken] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [asking, setAsking] = useState<"copy" | "import">();
  const [view, setView] = useState<"rules" | "publication">("rules");
  const [working, setWorking] = useState(false);
  /** A publication was stopped: another administrator was faster. */
  const [told, setTold] = useState(false);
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
    await run(async () => {
      await flushDraft();
      let results;
      try {
        results = await api.policyPublish(roomId, force);
      } catch (e) {
        if (api.toAppError(e).code !== "policy_changed_elsewhere") throw e;
        await loadStatus();
        setTold(true);
        setView("publication");
        return;
      }
      setTold(false);
      notify(t("policy.published"));
      reportResults(results, (pk) => status?.pcs.find((p) => p.agent_pk === pk)?.pc_name ?? pk);
      await loadStatus();
    });
    setWorking(false);
  };
  const accept = () => {
    void run(async () => {
      await api.policyAccept(roomId);
      await Promise.all([loadDraft(), loadStatus()]);
      setTold(false);
      setView("rules");
      notify(t("policy.accepted"));
    });
  };
  const copyFrom = (from: string) => {
    setAsking(undefined);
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
  const setWindows = (part: Partial<WindowsPolicy>) =>
    change({ ...draft, windows: { ...draft.windows, ...part } });
  const setLock = (part: Partial<LockPolicy>) =>
    change({ ...draft, lock: { ...draft.lock, ...part } });
  const setLogin = (part: Partial<LoginPolicy>) =>
    change({ ...draft, login: { ...draft.login, ...part } });
  const others = rooms.filter((r) => r.room_id !== roomId);
  const unpublished = dirty || status.unpublished;

  if (view === "publication")
    return (
      <PublicationPage
        room={rooms.find((r) => r.room_id === roomId)?.name ?? ""}
        status={status}
        working={working}
        select={select}
        // The first time it looks whose policy is there; after that the person knows.
        onPublish={() => void publish(status.can_accept || told)}
        onAccept={accept}
        onBack={() => setView("rules")}
      />
    );

  const got = status.pcs.filter((pc) => pc.state === "current").length;
  const lists = { hard: guard.hard, block: guard.block, allow: guard.allow };
  return (
    <>
      <PageHead title={t("admin.tab_policy")} help={t("policy.help")}>
        <div className="flex flex-wrap items-end gap-2">
          {select}
          <Button kind="secondary" disabled={others.length === 0} onClick={() => setAsking("copy")}>
            {t("policy.copy")}
          </Button>
        </div>
      </PageHead>
      <div
        className={`sticky top-0 z-10 mb-6 flex flex-wrap items-center gap-x-5 gap-y-3 rounded-lg px-5 py-3.5 ${unpublished ? "dark bg-ink text-white" : "bg-ground"}`}
      >
        <p className="min-w-0 flex-1 basis-60">
          <strong className="block">
            {status.published_serial === 0
              ? t("policy.none_title")
              : !unpublished
                ? t("policy.all_published")
                : status.changes > 0
                  ? t("policy.changes", { count: status.changes })
                  : t("policy.unpublished")}
          </strong>
          {status.published_serial === 0 && <span className="text-[0.9375rem]">{t("policy.none_text")}</span>}
        </p>
        {status.pcs.length > 0 && status.published_serial > 0 && (
          <>
            <Desks
              on={status.pcs.map((pc) => pc.state === "current")}
              columns={Math.max(6, Math.ceil(status.pcs.length / 3))}
              label={t("policy.got", { count: got, total: status.pcs.length })}
            />
            <button
              type="button"
              onClick={() => setView("publication")}
              className="min-h-10 text-[0.9375rem] underline underline-offset-3"
            >
              {t("policy.got", { count: got, total: status.pcs.length })}
            </button>
          </>
        )}
        <Button
          kind={unpublished ? "secondary" : "primary"}
          disabled={!unpublished || working}
          onClick={() => void publish()}
        >
          {working ? t("common.wait") : t("policy.publish")}
        </Button>
      </div>
      {(status.foreign !== null || status.serial_jump) && (
        <Note
          role="alert"
          tone={status.foreign_revoked ? "red" : "yellow"}
          className="mb-6"
          action={
            <Button kind="secondary" small onClick={() => setView("publication")}>
              {t("policy.look")}
            </Button>
          }
        >
          {status.foreign !== null
            ? t(status.foreign_revoked ? "policy.foreign_revoked" : "policy.foreign", { name: status.foreign })
            : t(status.has_org_key ? "policy.serial_jump" : "policy.serial_jump_deputy")}
        </Note>
      )}

      <Card title={t("policy.logs_sites")} help={t("policy.sites_help")}>
        <Radios
          label={t("policy.mode")}
          value={guard.mode}
          onChange={(mode) => setGuard({ mode: mode as GuardMode })}
          options={[
            { value: "blocklist", text: t("policy.mode_blocklist") },
            { value: "allowlist", text: t("policy.mode_allowlist") },
          ]}
        />
        <section aria-label={t("policy.lists")} className="mt-6 grid gap-x-6 gap-y-8 md:grid-cols-3">
          {LISTS.map((list) => (
            <RuleListEditor
              key={list}
              list={list}
              rules={guard[list]}
              onChange={(rules) => setGuard({ [list]: rules })}
            />
          ))}
        </section>
        <Button kind="secondary" small icon="file" className="mt-4" onClick={() => setAsking("import")}>
          {t("policy.import")}
        </Button>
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
      <BrowserCard browser={draft.browser} ready={options.extension_ready} onChange={setBrowser} />
      <WindowsCard
        windows={draft.windows}
        applocker={draft.apps.applocker}
        applockerOk={options.applocker_ok}
        pcs={status.pcs}
        published={status.published_serial > 0}
        onChange={setWindows}
      />
      <LockCard lock={draft.lock} onChange={setLock} />
      <Card title={t("policy.search_section")}>
        <div className="space-y-4">
          <Check
            label={t("policy.safe_search")}
            help={t("policy.safe_search_help")}
            on={guard.safe_search}
            onChange={(safe_search) => setGuard({ safe_search })}
          />
          <SelectField
            className="w-55"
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
        <div className="space-y-3.5">
          <Check
            label={t("policy.may_allow")}
            help={t("policy.may_allow_help")}
            on={lesson.may_allow === "soft"}
            onChange={(on) => setLesson({ may_allow: on ? "soft" : "none" })}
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
      <Card title={t("policy.login")}>
        <Radios
          label={t("policy.login_mode")}
          value={draft.login.mode}
          onChange={(mode) => setLogin({ mode: mode as LoginMode })}
          options={[
            { value: "seat", text: t("policy.login_seat"), help: t("policy.login_seat_help") },
            { value: "pin", text: t("policy.login_pin"), help: t("policy.login_pin_help") },
            { value: "off", text: t("policy.login_off"), help: t("policy.login_off_help") },
          ]}
        />
        <div className="mt-5 flex flex-wrap items-start gap-x-5 gap-y-4">
          <LangField label={t("policy.lang")} value={draft.lang} onChange={(lang) => change({ ...draft, lang })} />
          <CheckedField
            label={t("policy.auto_logout")}
            hint={t("policy.auto_logout_help")}
            error={t("policy.bad_auto_logout")}
            value={draft.login.auto_logout_min}
            format={String}
            parse={(text) => parseNumber(text, 0, 240)}
            onChange={(auto_logout_min) => setLogin({ auto_logout_min })}
          />
        </div>
      </Card>
      <Card title={t("policy.logs")} help={t("policy.logs_help")}>
        <div className="flex flex-wrap gap-x-7 gap-y-3">
          <Check label={t("policy.logs_sites")} on={logs.sites} onChange={(sites) => setLogs({ sites })} />
          <Check label={t("policy.logs_apps")} on={logs.apps} onChange={(apps) => setLogs({ apps })} />
          <Check label={t("policy.logs_titles")} on={logs.titles} onChange={(titles) => setLogs({ titles })} />
        </div>
        <CheckedField
          label={t("policy.logs_days")}
          error={t("policy.bad_retention")}
          value={logs.retention_days}
          format={String}
          parse={parseDays}
          onChange={(retention_days) => setLogs({ retention_days })}
          className="mt-4 w-50"
        />
      </Card>
      <TechnicalCard guard={guard} freeze={draft.freeze} onGuard={setGuard} onFreeze={setFreeze} />
      {asking === "copy" && (
        <CopyModal
          name={rooms.find((r) => r.room_id === roomId)?.name ?? ""}
          rooms={others}
          onCopy={copyFrom}
          onClose={() => setAsking(undefined)}
        />
      )}
      {asking === "import" && (
        <RuleImport
          lists={lists}
          onAdd={(list, rules) => setGuard({ [list]: [...guard[list], ...rules].sort() })}
          onClose={() => setAsking(undefined)}
        />
      )}
    </>
  );
}

export function PolicyTab() {
  const { rooms, room, setRoomId } = useRoomChoice();
  if (rooms.length === 0 || room === undefined)
    return (
      <>
        <PageHead title={t("admin.tab_policy")} help={t("policy.help")} />
        <Empty icon="room" title={t("rooms.empty_title")} text={t("rooms.empty_text")} />
      </>
    );
  return (
    <PolicySheet
      key={room.room_id}
      roomId={room.room_id}
      select={<RoomSelect value={room.room_id} onChange={setRoomId} />}
    />
  );
}
