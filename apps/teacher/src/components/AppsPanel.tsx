import { Button, Icon, Note, Segments, t } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { inUse, programFile, programName } from "../programs";
import { clock } from "../text";
import { CloseProgramModal } from "./ActionModals";
import { Check } from "./Check";
import {
  AddRule,
  ATTEMPTS,
  HEAD,
  LayerProblems,
  More,
  nameOf,
  overInternet,
  RuleList,
  isProgram,
  RulesEnd,
  Rows,
  Tabs,
  type Act,
  type RowButton,
  type RowData,
} from "./LessonParts";
import { Split } from "./PageHead";

/** The programs that the class uses, live, and which of them it may use. */
export function AppsPanel({ snapshot, launchers = [], act }: {
  snapshot: api.RoomSnapshot;
  launchers?: api.LauncherInfo[] | undefined;
  act: Act;
}) {
  const { lesson, layer: info, rights, pcs } = snapshot;
  const [view, setView] = useState<"who" | "what">("who");
  const [rest, setRest] = useState(false);
  const [all, setAll] = useState(false);
  const [closing, setClosing] = useState<{ exe: string; pcs: api.PcInfo[] }>();
  const mine = lesson?.mine === true;
  // Over the internet a computer takes only templates (6.3.7).
  const templatesOnly = overInternet(snapshot);
  const manual = mine && !templatesOnly;
  const only = info?.layer.only_exe === true;
  const allow = info?.layer.allow_exe ?? [];
  const block = info?.layer.block_exe ?? [];
  const devMode = info?.layer.dev_mode === true;
  const noDevMode = rights?.may_dev_mode === false;
  const named = (exe: string) => programName(exe, launchers);
  const closed = (exe: string) => (only ? !allow.includes(exe.toLowerCase()) : block.includes(exe.toLowerCase()));

  const permit = (exe: string) => () => api.layerSet({ t: "allow_exe", name: exe, allow: true });
  const start = async ({ id, exe, name }: api.LauncherInfo) => {
    // Else it would be closed at once.
    if (only && closed(exe) && !(await act(permit(exe)))) return;
    await act(() => api.appRun("all", id), (count) => t("tools.ran", { name, count }));
  };
  const buttons = (exe: string, on: api.PcInfo[]): RowButton[] =>
    closed(exe)
      ? [
          {
            text: t("layer.add_allow"),
            label: t("rules.allow_app", { name: named(exe) }),
            kind: "secondary",
            disabled: !manual,
            onClick: () => void act(permit(exe)),
          },
        ]
      : [
          {
            text: t("tools.do_close"),
            label: `${t("apps.close_one", { name: named(exe) })}, ${on.length === 1 ? on[0]?.pc_name : t("apps.on_pcs", { count: on.length })}`,
            disabled: !mine,
            onClick: () => setClosing({ exe, pcs: on }),
          },
          {
            text: t("rules.forbid"),
            label: t("rules.forbid_app", { name: named(exe) }),
            disabled: !manual,
            onClick: () => void act(() => api.layerSet({ t: "exe", name: exe, block: true })),
          },
        ];

  const online = pcs.filter((pc) => pc.connected);
  const uses = online.flatMap((pc) => {
    const active = inUse(pc);
    return active ? [{ pc, exe: active.exe, title: active.title }] : [];
  });
  const behind = (pc: api.PcInfo) => pc.behind.map(named).join(", ");
  const rows =
    view === "who"
      ? uses.map(({ pc, exe, title }): RowData => ({
          key: pc.agent_pk,
          who: nameOf(pc),
          where: pc.student ? pc.pc_name : "",
          what: named(exe),
          title: [exe, title].filter((x) => x !== "").join("\n"),
          ...(closed(exe) && { says: t("rules.is_closed"), tone: "closed" as const, icon: "ban" as const }),
          ...(pc.behind.length > 0 && { also: t("rules.also", { list: behind(pc) }) }),
          buttons: buttons(exe, [pc]),
        }))
      : [...new Set(uses.map(({ exe }) => exe))]
          .map((exe) => ({ exe, on: uses.filter((x) => x.exe === exe).map(({ pc }) => pc) }))
          .sort((a, b) => b.on.length - a.on.length)
          .map(({ exe, on }): RowData => ({
            key: exe,
            who: named(exe),
            where: t("lesson.pupils", { count: on.length }),
            what: on.map(nameOf).join(", "),
            tone: closed(exe) ? "closed" : "quiet",
            title: exe,
            buttons: buttons(exe, on),
          }));
  const quiet = online
    .filter((pc) => inUse(pc) === null)
    .map((pc): RowData => ({
      key: pc.agent_pk,
      who: nameOf(pc),
      where: pc.student ? pc.pc_name : "",
      what: t(pc.user === null ? "tile.no_user" : "tile.desktop"),
      tone: "quiet",
      ...(pc.behind.length > 0 && { also: t("rules.behind", { list: behind(pc) }) }),
    }));
  /** The newest attempt of every computer at every program that is still closed. */
  const attempts = snapshot.blocked
    .filter((b) => isProgram(b) && (b.rule === "app_base" || closed(b.host)))
    .filter((b, i, all) => all.findIndex((x) => x.pc_name === b.pc_name && x.host === b.host) === i)
    .map((b): RowData => {
      const pc = pcs.find((x) => x.pc_name === b.pc_name);
      const base = b.rule === "app_base";
      return {
        key: `stop ${b.pc_name} ${b.host}`,
        who: pc ? nameOf(pc) : b.pc_name,
        where: pc?.student ? b.pc_name : "",
        what: named(b.host),
        says: t("rules.tried_app", { time: clock(b.ts_ms).slice(0, 5) }),
        title: base ? t("reason.base") : b.host,
        icon: "ban",
        tone: "stopped",
        buttons: [
          {
            text: t("layer.add_allow"),
            label: t("rules.allow_app", { name: named(b.host) }),
            kind: "secondary",
            disabled: !manual || base,
            onClick: () => void act(permit(b.host)),
          },
        ],
      };
    });
  const item = (exe: string) => ({ rule: exe, text: named(exe) });
  return (
    <Split
      title={t("apps.title")}
      choice={
        <Segments
          label={t("rules.app_mode")}
          value={only ? "only" : "usual"}
          disabled={!manual}
          options={[
            { value: "usual", text: t("layer.usual"), icon: "apps" },
            { value: "only", text: t("rules.only"), icon: "check" },
          ]}
          onChange={(next) => void act(() => api.layerSet({ t: "only_exe", on: next === "only" }))}
        />
      }
      sideLabel={t("rules.label")}
      side={
        <>
          <section aria-label={t("apps.run_all")}>
            <h2 className={HEAD}>{t("apps.run_all")}</h2>
            {launchers.length === 0 && <p className="text-[0.90625rem] text-muted">{t("tools.no_launchers")}</p>}
            <div className="grid grid-cols-2 gap-2">
              {launchers.map((launcher) => (
                <Button
                  key={launcher.id}
                  kind="secondary"
                  className="px-2!"
                  title={launcher.name}
                  disabled={!mine || (only && closed(launcher.exe) && !manual)}
                  onClick={() => void start(launcher)}
                >
                  <Icon name="run" className="size-4.5" />
                  <span className="min-w-0 truncate">{launcher.name}</span>
                </Button>
              ))}
            </div>
          </section>
          <AddRule
            title={t("rules.add_app")}
            label={t("rules.app_name")}
            placeholder={t("rules.app_hint")}
            options={[...new Set([...launchers.map((l) => l.name), ...snapshot.programs.map(named)])]}
            // Where only the listed programs run, there is nothing to forbid.
            noBlock={only}
            disabled={!manual}
            act={act}
            onAdd={(text, yes) => {
              const inUseNow = snapshot.programs.find((exe) => named(exe).toLowerCase() === text.toLowerCase());
              const name = inUseNow ?? programFile(text, launchers);
              return api.layerSet(yes ? { t: "allow_exe", name, allow: true } : { t: "exe", name, block: true });
            }}
          />
          {(only || allow.length > 0) && (
            <RuleList
              title={t("rules.allowed")}
              tone="green"
              items={allow.map(item)}
              empty={t("rules.only_empty_apps")}
              disabled={!manual}
              onRemove={(name) => void act(() => api.layerSet({ t: "allow_exe", name, allow: false }))}
            />
          )}
          {!only && (
            <RuleList
              title={t("rules.forbidden")}
              tone="danger"
              items={block.map(item)}
              empty={t("rules.none")}
              disabled={!manual}
              onRemove={(name) => void act(() => api.layerSet({ t: "exe", name, block: false }))}
            />
          )}
          <section className="border-t border-line pt-4">
            <Check
              label={t("rules.own_programs")}
              title={t("rules.own_programs_where")}
              on={devMode}
              disabled={!manual || (noDevMode && !devMode)}
              onChange={(on) => void act(() => api.layerSet({ t: "dev_mode", on }))}
            />
            <p className="mt-1 ml-7.5 text-[0.90625rem] text-muted">
              {t(noDevMode ? "layer.no_dev_mode" : "rules.own_programs_help")}
              {!noDevMode && rights?.applocker === false && ` ${t("layer.dev_mode_idle")}`}
            </p>
          </section>
          <RulesEnd snapshot={snapshot} act={act} />
        </>
      }
    >
      <p className="mt-2 text-muted">{t(only ? "rules.apps_only" : "rules.apps_usual")}</p>
      {mine && templatesOnly && (
        <Note tone="blue" icon="wifi" role="note" className="mt-4">
          {t("net.templates_only")}
        </Note>
      )}
      <LayerProblems pcs={pcs} />
      <Tabs
        value={view}
        options={[
          ["who", t("rules.by_student")],
          ["what", t("rules.by_app")],
        ]}
        onChange={setView}
      />
      <Rows label={t("layer.attempts")} rows={all ? attempts : attempts.slice(0, ATTEMPTS)} />
      {attempts.length > ATTEMPTS && (
        <More text={t("rules.more_attempts", { count: attempts.length - ATTEMPTS })} open={all} onToggle={() => setAll(!all)} />
      )}
      <Rows label={t("apps.open_now")} rows={rows} />
      {quiet.length > 0 && (
        <More text={t("rules.idle_count", { count: quiet.length })} open={rest} onToggle={() => setRest(!rest)} />
      )}
      {rest && <Rows label={t("tile.desktop")} rows={quiet} />}
      {online.length === 0 && <p className="py-4 text-muted">{t("rules.nobody")}</p>}
      {closing && (
        <CloseProgramModal
          name={named(closing.exe)}
          onSend={() => {
            setClosing(undefined);
            void act(() => api.appClose(closing.pcs.map((pc) => pc.agent_pk), closing.exe), (count) =>
              t("tools.closed", { name: named(closing.exe), count }),
            );
          }}
          onClose={() => setClosing(undefined)}
        />
      )}
    </Split>
  );
}
