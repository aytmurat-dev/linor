import type { TemplateInfo } from "@linor/proto";
import { Button, errorText, Icon, IconButton, Note, Segments, t, Tag, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { clock, reasonText } from "../text";
import { ConfirmModal } from "./ConfirmModal";
import { Categories, HEAD, LayerProblems, overInternet, Requests, type Act } from "./LessonParts";
import { NameModal } from "./NameModal";
import { PageHead } from "./PageHead";
import { SiteSets } from "./SiteSets";

const MAX_TEMPLATE_NAME = 40;

function SiteField({ list, disabled, note, act }: {
  list: api.LayerList;
  disabled: boolean;
  note?: string;
  act: Act;
}) {
  const [text, setText] = useState("");
  const [error, setError] = useState<string>();
  const add = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (text.trim() === "" || disabled) return;
    await act(async () => {
      try {
        const results = await api.layerSet({ t: "add", list, text });
        setText("");
        return results;
      } catch (e) {
        const { code, params } = api.toAppError(e);
        if (code !== "bad_rule") throw e;
        setError(list === "allow" && text.includes("/") ? t("policy.no_path") : errorText(code, params));
        return [];
      }
    });
  };
  return (
    <form onSubmit={(e) => void add(e)} className="flex items-start gap-2">
      <TextField
        className="min-w-0 flex-1"
        label={t(`layer.${list}`)}
        value={text}
        disabled={disabled}
        placeholder="example.com"
        hint={note ?? (text.includes("/") ? t("layer.sections") : undefined)}
        error={error}
        onChange={(value) => {
          setText(value);
          setError(undefined);
        }}
      />
      <Button type="submit" kind="secondary" className="mt-7 shrink-0" disabled={disabled || text.trim() === ""}>
        {t(`layer.add_${list}`)}
      </Button>
    </form>
  );
}

function Rules({ title, list, rules, disabled, act }: {
  title: string;
  list: api.LayerList;
  rules: string[];
  disabled: boolean;
  act: Act;
}) {
  if (rules.length === 0) return null;
  return (
    <ul aria-label={title} className="mt-3">
      {rules.map((rule) => (
        <li key={rule} className="flex animate-in items-center gap-2 border-b border-line py-0.5">
          <span className="min-w-0 flex-1 font-semibold break-all select-text">{rule}</span>
          <IconButton
            icon="x"
            label={`${t("layer.remove")}: ${rule}`}
            className="text-muted hover:text-danger"
            disabled={disabled}
            onClick={() => void act(() => api.layerSet({ t: "remove", list, rule }))}
          />
        </li>
      ))}
    </ul>
  );
}

function Templates({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const { run, notify } = useStore();
  const [templates, setTemplates] = useState<TemplateInfo[]>([]);
  const [naming, setNaming] = useState(false);
  const [deleting, setDeleting] = useState<TemplateInfo>();
  const mine = snapshot.lesson?.mine === true;
  const used = templates.find((x) => x.template_id === snapshot.layer?.template_id);

  const load = useCallback(() => run(async () => setTemplates(await api.templateList())), [run]);
  useEffect(() => void load(), [load]);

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
    <section aria-label={t("template.title")}>
      <h2 className={HEAD}>{t("template.title")}</h2>
      {templates.length === 0 && <p className="text-muted">{t("template.none")}</p>}
      <ul>
        {templates.map((template) => (
          <li key={template.template_id} className="flex items-center gap-2 border-b border-line py-1.5">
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
                onClick={() => void act(() => api.templateApply(template.template_id))}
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
        {t("template.save")}
      </Button>
      {naming && (
        <NameModal
          title={t("template.save")}
          label={t("template.name")}
          max={MAX_TEMPLATE_NAME}
          onSave={(name) => void save(name)}
          onClose={() => setNaming(false)}
        />
      )}
      {deleting && (
        <ConfirmModal
          title={t("template.delete")}
          action={t("template.delete")}
          danger
          onConfirm={() => void remove(deleting.template_id)}
          onClose={() => setDeleting(undefined)}
        >
          <p>{t("template.delete_confirm", { name: deleting.name })}</p>
        </ConfirmModal>
      )}
    </section>
  );
}

/** Rules of the lesson for all connected computers (2.8.3-2.8.7). */
export function InternetPanel({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const { lesson, layer: info, rights, blocked, pcs } = snapshot;
  const mine = lesson?.mine === true;
  const layer = info?.layer;
  const only = layer?.mode === "allowlist";
  const noAllow = rights?.may_allow === "none";
  const noAllowlist = rights?.may_allowlist === false;
  // Over the internet a computer takes only templates (6.3.7).
  const templatesOnly = overInternet(snapshot);
  const manual = mine && !templatesOnly;
  const asks = snapshot.requests.length;
  const refused = pcs.some((pc) => pc.partial.length > 0 || pc.layer_error !== null);
  return (
    <>
      <PageHead title={t("nav.sites")} help={t(mine ? "layer.help" : "layer.need_lesson")}>
        <Button kind="secondary" icon="restore" disabled={!mine || info === null} onClick={() => void act(api.layerClear)}>
          {t("layer.clear")}
        </Button>
      </PageHead>
      {mine && templatesOnly && (
        <Note tone="blue" icon="wifi" role="note" className="mb-6">
          {t("net.templates_only")}
        </Note>
      )}
      <div className="grid items-start gap-x-12 gap-y-10 xl:grid-cols-[minmax(0,1fr)_20rem]">
        <div className="flex min-w-0 flex-col gap-10">
          <div className="flex flex-col items-start gap-2.5">
            <Segments
              label={t("layer.mode")}
              value={only ? "allowlist" : "inherit"}
              disabled={!manual}
              options={[
                { value: "inherit", text: t("layer.usual"), icon: "web" },
                { value: "allowlist", text: t("layer.only"), icon: "list", disabled: noAllowlist && !only },
              ]}
              onChange={(mode) => void act(() => api.layerSet({ t: "mode", mode }))}
            />
            {noAllowlist && <p className="text-xs text-muted">{t("layer.no_allowlist")}</p>}
            {only && layer.allow.length === 0 && <Note>{t("layer.only_empty")}</Note>}
          </div>
          <div className="grid items-start gap-x-8 gap-y-10 lg:grid-cols-2">
            <section aria-label={t("layer.allowed_list")} className="min-w-0">
              <h2 className="mb-4 flex items-center gap-2.5 border-b-3 border-green pb-2.5 text-xl leading-tight font-extrabold">
                <Icon name="check" />
                {only ? t("layer.only_list") : t("layer.allowed_list")}
              </h2>
              <SiteField
                list="allow"
                disabled={!manual || noAllow}
                note={noAllow ? t("layer.no_allow") : undefined}
                act={act}
              />
              {only && (
                <SiteSets
                  disabled={!manual || noAllow}
                  onAdd={(domains) =>
                    void act(() => api.layerSet({ t: "add", list: "allow", text: domains.join(" ") }))
                  }
                />
              )}
              <Rules title={t("layer.allowed_list")} list="allow" rules={layer?.allow ?? []} disabled={!manual} act={act} />
            </section>
            <section aria-label={t("layer.blocked_list")} className="min-w-0">
              <h2 className="mb-4 flex items-center gap-2.5 border-b-3 border-danger pb-2.5 text-xl leading-tight font-extrabold">
                <Icon name="ban" />
                {t("layer.blocked_list")}
              </h2>
              <SiteField
                list="block"
                disabled={!manual}
                note={layer?.block.some((rule) => rule.includes("/")) ? t("layer.sections") : undefined}
                act={act}
              />
              <Rules title={t("layer.blocked_list")} list="block" rules={layer?.block ?? []} disabled={!manual} act={act} />
            </section>
          </div>
          <Categories snapshot={snapshot} act={act} />
        </div>
        <div className="flex min-w-0 flex-col gap-10">
          {(asks > 0 || refused) && (
            <section aria-label={t("access.title")} className="rounded-lg bg-sun-soft px-5 pt-4 pb-1.5">
              {asks > 0 && <h2 className="mb-2 text-lg font-extrabold">{`${t("access.title")} (${asks})`}</h2>}
              <ul>
                <Requests snapshot={snapshot} act={act} />
                <LayerProblems pcs={pcs} />
              </ul>
            </section>
          )}
          <section aria-label={t("layer.attempts")}>
            <h2 className={HEAD}>{t("layer.attempts")}</h2>
            {blocked.length === 0 && <p className="text-muted">{t("layer.no_attempts")}</p>}
            <ul className="max-h-96 overflow-y-auto">
              {blocked.map((b, i) => (
                <li
                  key={`${b.ts_ms} ${b.pc_name} ${b.host} ${i}`}
                  className="flex items-start gap-3 border-b border-line py-2.5"
                >
                  <div className="min-w-0 flex-1">
                    <p className="font-bold break-all select-text">{b.host}</p>
                    <p className="text-xs text-muted tabular-nums">{`${b.pc_name}, ${clock(b.ts_ms).slice(0, 5)}`}</p>
                    <p className="text-xs text-muted">{reasonText(b.rule)}</p>
                  </div>
                  <Button
                    kind="secondary"
                    small
                    aria-label={`${t("layer.add_allow")}: ${b.host}`}
                    disabled={!manual || noAllow || b.rule.startsWith("hard")}
                    onClick={() => void act(() => api.layerSet({ t: "add", list: "allow", text: b.host }))}
                  >
                    {t("tools.do_open")}
                  </Button>
                </li>
              ))}
            </ul>
          </section>
          <Templates snapshot={snapshot} act={act} />
        </div>
      </div>
    </>
  );
}
