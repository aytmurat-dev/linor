import type { TemplateInfo } from "@linor/proto";
import { Button, IconButton, Segments, t, Tag } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { isBrowser, programName } from "../programs";
import { covers } from "../sites";
import { useStore } from "../store";
import { categoryText, clock, reasonText } from "../text";
import { Check } from "./Check";
import { ConfirmModal } from "./ConfirmModal";
import {
  AddRule,
  ATTEMPTS,
  Fold,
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
import { NameModal } from "./NameModal";
import { PAGE, PageHead, Split } from "./PageHead";
import { SiteSets } from "./SiteSets";
import { TemplateList } from "./TemplateList";

const MAX_TEMPLATE_NAME = 40;

function Templates({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const { run, notify } = useStore();
  const [templates, setTemplates] = useState<TemplateInfo[]>([]);
  const [naming, setNaming] = useState(false);
  const [deleting, setDeleting] = useState<TemplateInfo>();
  const [replacing, setReplacing] = useState<TemplateInfo>();
  const mine = snapshot.lesson?.mine === true;
  const used = templates.find((x) => x.template_id === snapshot.layer?.template_id);

  const load = useCallback(() => run(async () => setTemplates(await api.templateList())), [run]);
  useEffect(() => void load(), [load]);

  const apply = (id: string) => {
    useStore.setState({ keptSites: null });
    void act(() => api.templateApply(id));
  };
  // What was typed by hand is nowhere else.
  const byHand = snapshot.layer !== null && snapshot.layer.template_id === null;
  const save = async (name: string) => {
    setNaming(false);
    if (await run(async () => void (await api.templateSave(name)))) {
      notify(t("template.saved"));
      await load();
    }
  };
  const remove = async (id: string) => {
    setDeleting(undefined);
    await run(() => api.templateDelete(id));
    await load();
  };
  return (
    <Fold title={t("template.title")} says={used?.name ?? t("template.count", { count: templates.length })}>
      {templates.length === 0 && <p className="text-muted">{t("template.none")}</p>}
      <ul>
        {templates.map((template) => (
          <li key={template.template_id} className="flex min-h-11.5 items-center gap-2">
            <span className="min-w-0 flex-1 truncate font-semibold" title={template.name}>
              {template.name}
            </span>
            {template === used ? (
              <Tag tone="green">{t("template.used")}</Tag>
            ) : (
              <Button
                kind="secondary"
                small
                aria-label={`${t("template.apply")}: ${template.name}`}
                disabled={!mine}
                onClick={() => (byHand ? setReplacing(template) : apply(template.template_id))}
              >
                {t("template.apply")}
              </Button>
            )}
            <IconButton
              icon="trash"
              label={`${t("template.delete")}: ${template.name}`}
              className="text-muted hover:text-danger"
              onClick={() => setDeleting(template)}
            />
          </li>
        ))}
      </ul>
      <Button
        kind="secondary"
        small
        icon="plus"
        className="mt-3"
        disabled={!mine || snapshot.layer === null}
        onClick={() => setNaming(true)}
      >
        {t("rules.keep")}
      </Button>
      {naming && (
        <NameModal
          title={t("template.save")}
          label={t("template.name")}
          max={MAX_TEMPLATE_NAME}
          taken={templates.map((x) => x.name)}
          onSave={(name) => void save(name)}
          onClose={() => setNaming(false)}
        />
      )}
      {replacing && (
        <ConfirmModal
          title={`${t("template.apply")}: ${replacing.name}`}
          action={t("template.apply")}
          onConfirm={() => {
            setReplacing(undefined);
            apply(replacing.template_id);
          }}
          onClose={() => setReplacing(undefined)}
        >
          <p>{t("template.replace_confirm")}</p>
        </ConfirmModal>
      )}
      {deleting && (
        <ConfirmModal
          title={t("template.delete_title", { name: deleting.name })}
          icon="trash"
          action={t("template.delete")}
          danger
          onConfirm={() => void remove(deleting.template_id)}
          onClose={() => setDeleting(undefined)}
        >
          <p>{t("template.delete_confirm")}</p>
        </ConfirmModal>
      )}
    </Fold>
  );
}

/** Blocked categories that the teacher may open (5.4.9). */
function Categories({ snapshot, disabled, act }: { snapshot: api.RoomSnapshot; disabled: boolean; act: Act }) {
  const opened = snapshot.layer?.layer.open_categories ?? [];
  const names = snapshot.rights?.may_open_categories ?? [];
  if (names.length === 0) return null;
  return (
    <Fold title={t("rules.categories")} says={opened.length > 0 ? t("rules.categories_open", { count: opened.length }) : undefined}>
      <div className="flex flex-col gap-3">
        {names.map((name) => (
          <Check
            key={name}
            label={categoryText(name)}
            on={opened.includes(name)}
            disabled={disabled}
            onChange={(open) => void act(() => api.layerSet({ t: "category", name, open }))}
          />
        ))}
      </div>
      <p className="mt-3 text-[0.90625rem] text-muted">{t("rules.categories_help")}</p>
    </Fold>
  );
}

type Mode = "usual" | "only" | "shut";

/** The sites that the class has open, live, and which of them it may open (2.8.3-2.8.7). */
export function InternetPanel({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const { lesson, layer: info, rights, blocked, requests, pcs } = snapshot;
  const keptSites = useStore((s) => s.keptSites);
  const [view, setView] = useState<"who" | "what">("who");
  const [rest, setRest] = useState(false);
  const [all, setAll] = useState(false);
  const mine = lesson?.mine === true;
  const allow = info?.layer.allow ?? [];
  const block = info?.layer.block ?? [];
  const only = info?.layer.mode === "allowlist";
  const mode: Mode = !only ? "usual" : keptSites !== null && allow.length === 0 ? "shut" : "only";
  const noAllow = rights?.may_allow === "none";
  const noAllowlist = rights?.may_allowlist === false;
  // Over the internet a computer takes only templates (6.3.7).
  const templatesOnly = overInternet(snapshot);
  const manual = mine && !templatesOnly;
  const closed = (host: string) =>
    only ? !allow.some((rule) => covers(rule, host)) : block.some((rule) => covers(rule, host));

  const add = (list: api.LayerList, text: string) => () => api.layerSet({ t: "add", list, text });
  const choose = async (next: Mode) => {
    if (next === mode) return;
    if (next === "shut") {
      if (await act(() => api.layerSet({ t: "shut" }))) useStore.setState({ keptSites: allow });
      return;
    }
    const wanted = next === "only" ? "allowlist" : "inherit";
    if ((only !== (next === "only")) && !(await act(() => api.layerSet({ t: "mode", mode: wanted })))) return;
    useStore.setState({ keptSites: null });
    // The list comes back as it was before everything was closed.
    if (mode === "shut" && keptSites && keptSites.length > 0) await act(add("allow", keptSites.join(" ")));
  };

  const permit = (host: string, kind: RowButton["kind"] = "secondary", hard = false): RowButton => ({
    text: t("layer.add_allow"),
    label: t("rules.allow_site", { name: host }),
    kind,
    disabled: !manual || noAllow || hard,
    onClick: () => void act(add("allow", host)),
  });
  const forbid = (host: string): RowButton => ({
    text: t("rules.forbid"),
    label: t("rules.forbid_site", { name: host }),
    disabled: !manual,
    onClick: () => void act(add("block", host)),
  });
  const choice = (host: string) => (closed(host) ? permit(host) : forbid(host));

  const asks = requests.map((r): RowData => {
    const pc = pcs.find((x) => x.agent_pk === r.agent_pk);
    return {
      key: `ask ${r.agent_pk} ${r.host}`,
      who: pc ? nameOf(pc) : r.pc_name,
      where: pc?.student ? r.pc_name : "",
      what: r.host,
      says: r.hard !== null ? reasonText(r.hard) : t("rules.asks"),
      icon: "hand",
      tone: "asks",
      buttons: [
        {
          text: t("rules.refuse"),
          label: `${t("rules.refuse")}: ${r.pc_name}, ${r.host}`,
          kind: "secondary",
          disabled: !mine,
          onClick: () => void useStore.getState().run(() => api.requestRefuse(r.agent_pk, r.host)),
        },
        permit(r.host, "primary", r.hard !== null),
      ],
    };
  });
  /** The newest attempt of every computer at every site that is still closed. */
  const attempts = blocked
    .filter((b) => !isProgram(b))
    .filter((b, i) => blocked.findIndex((x) => x.pc_name === b.pc_name && x.host === b.host) === i)
    .filter((b) => !allow.some((rule) => covers(rule, b.host)))
    .map((b): RowData => {
      const pc = pcs.find((x) => x.pc_name === b.pc_name);
      return {
        key: `stop ${b.pc_name} ${b.host}`,
        who: pc ? nameOf(pc) : b.pc_name,
        where: pc?.student ? b.pc_name : "",
        what: b.host,
        says: t("rules.tried", { time: clock(b.ts_ms).slice(0, 5) }),
        title: reasonText(b.rule),
        icon: "ban",
        tone: "stopped",
        buttons: [permit(b.host, "secondary", b.rule.startsWith("hard"))],
      };
    });

  const online = pcs.filter((pc) => pc.connected);
  const shows = online.filter((pc) => pc.site !== null);
  const idle = online.filter((pc) => pc.site === null);
  const others = (pc: api.PcInfo) => pc.sites.filter((host) => host !== pc.site).join(", ");
  const hidden = idle.filter((pc) => pc.active && isBrowser(pc.active.exe));
  const away = idle.filter((pc) => !hidden.includes(pc));
  const live =
    view === "who"
      ? shows.map((pc): RowData => {
          const host = pc.site ?? "";
          return {
            key: pc.agent_pk,
            who: nameOf(pc),
            where: pc.student ? pc.pc_name : "",
            what: host,
            ...(closed(host) && { says: t("rules.is_closed"), tone: "closed" as const }),
            icon: closed(host) ? "ban" : "web",
            ...(others(pc) !== "" && { also: t("rules.also", { list: others(pc) }) }),
            buttons: [choice(host)],
          };
        })
      : [...new Set(shows.map((pc) => pc.site ?? ""))]
          .map((host) => ({ host, who: shows.filter((pc) => pc.site === host) }))
          .sort((a, b) => b.who.length - a.who.length)
          .map(({ host, who }): RowData => ({
            key: host,
            who: host,
            where: t("lesson.pupils", { count: who.length }),
            what: who.map(nameOf).join(", "),
            tone: closed(host) ? "closed" : "quiet",
            buttons: [choice(host)],
          }));
  const unseen = hidden.map((pc): RowData => ({
    key: `hidden ${pc.agent_pk}`,
    who: nameOf(pc),
    where: pc.student ? pc.pc_name : "",
    what: t("rules.site_hidden"),
    says: t("rules.site_hidden_why"),
    title: programName(pc.active?.exe ?? "", []),
    icon: "warn",
    tone: "closed",
  }));
  const quiet = away.map((pc): RowData => ({
    key: pc.agent_pk,
    who: nameOf(pc),
    where: pc.student ? pc.pc_name : "",
    what: t("rules.no_browser"),
    tone: "quiet",
    ...(pc.sites.length > 0 && { also: t("rules.behind", { list: pc.sites.join(", ") }) }),
  }));
  const says = { usual: "rules.sites_usual", only: "rules.sites_only", shut: "rules.sites_shut" } as const;
  const item = (rule: string) => ({ rule, text: rule });
  const remove = (list: api.LayerList) => (rule: string) => void act(() => api.layerSet({ t: "remove", list, rule }));
  const table = (
    <>
      <Tabs
        value={view}
        options={[
          ["who", t("rules.by_student")],
          ["what", t("rules.by_site")],
        ]}
        onChange={setView}
      />
      <Rows label={t("access.title")} rows={asks} />
      <Rows label={t("layer.attempts")} rows={all ? attempts : attempts.slice(0, ATTEMPTS)} />
      {attempts.length > ATTEMPTS && (
        <More text={t("rules.more_attempts", { count: attempts.length - ATTEMPTS })} open={all} onToggle={() => setAll(!all)} />
      )}
      <Rows label={t("rules.live_sites")} rows={[...unseen, ...live]} />
      {quiet.length > 0 && (
        <More text={t("rules.no_browser_count", { count: quiet.length })} open={rest} onToggle={() => setRest(!rest)} />
      )}
      {rest && <Rows label={t("rules.no_browser")} rows={quiet} />}
      {online.length === 0 && <p className="py-4 text-muted">{t("rules.nobody")}</p>}
    </>
  );
  if (mine && templatesOnly)
    return (
      <main className={PAGE}>
        <PageHead title={t("nav.sites")} help={t("net.templates_only")} />
        <TemplateList snapshot={snapshot} act={act} />
        <div className="mt-10">{table}</div>
      </main>
    );
  return (
    <Split
      title={t("nav.sites")}
      choice={
        <Segments
          label={t("layer.mode")}
          value={mode}
          disabled={!manual}
          options={[
            { value: "usual", text: t("layer.usual"), icon: "web" },
            { value: "only", text: t("rules.only"), icon: "check", disabled: noAllowlist && !only },
            { value: "shut", text: t("rules.shut"), icon: "lock", disabled: noAllowlist && !only },
          ]}
          onChange={(next) => void choose(next)}
        />
      }
      sideLabel={t("rules.label")}
      side={
        <>
          {mode !== "shut" && (
            <AddRule
              title={t("rules.add_site")}
              label={t("tools.address")}
              placeholder="example.com"
              options={[...new Set(online.flatMap((pc) => pc.sites))]}
              noAllow={noAllow ? t("layer.no_allow") : undefined}
              // Where only the listed sites open, there is nothing to forbid.
              noBlock={mode === "only"}
              disabled={!manual}
              act={act}
              onAdd={(text, yes) => add(yes ? "allow" : "block", text)()}
            >
              <SiteSets disabled={!manual || noAllow} onAdd={(domains) => void act(add("allow", domains.join(" ")))} />
            </AddRule>
          )}
          {mode !== "shut" && (
            <RuleList
              title={t("rules.allowed")}
              tone="green"
              items={allow.map(item)}
              empty={t(mode === "only" ? "rules.only_empty" : "rules.none")}
              disabled={!manual}
              onRemove={remove("allow")}
            />
          )}
          {mode === "usual" && (
            <RuleList
              title={t("rules.forbidden")}
              tone="danger"
              items={block.map(item)}
              empty={t("rules.none")}
              disabled={!manual}
              onRemove={remove("block")}
            />
          )}
          <div className="border-t border-line">
            {mode !== "shut" && <Categories snapshot={snapshot} disabled={!manual} act={act} />}
            <Templates snapshot={snapshot} act={act} />
          </div>
          <RulesEnd snapshot={snapshot} act={act} onClear={() => useStore.setState({ keptSites: null })} />
        </>
      }
    >
      <p className="mt-2 text-muted">
        {t(says[mode])}
        {noAllowlist && ` ${t("layer.no_allowlist")}`}
      </p>
      <LayerProblems pcs={pcs} />
      {table}
    </Split>
  );
}
