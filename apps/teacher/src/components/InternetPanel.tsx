import type { TemplateInfo } from "@linor/proto";
import { Button, errorText, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { clock, reasonText } from "../text";
import { ConfirmModal } from "./ConfirmModal";
import { Categories, overInternet, Programs, Requests, type Act } from "./LessonParts";
import { NameModal } from "./NameModal";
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
    <form onSubmit={(e) => void add(e)} className="mt-3 flex items-start gap-2">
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
      <Button type="submit" kind="secondary" className="mt-6.5" disabled={disabled || text.trim() === ""}>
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
    <section className="mt-4">
      <h3 className="text-xs text-muted">{`${title} (${rules.length})`}</h3>
      <ul aria-label={title} className="max-h-48 overflow-y-auto">
        {rules.map((rule) => (
          <li key={rule} className="flex items-center gap-2 border-b border-line py-1 last:border-0">
            <span className="min-w-0 flex-1 break-all select-text">{rule}</span>
            <button
              type="button"
              disabled={disabled}
              aria-label={`${t("layer.remove")}: ${rule}`}
              title={t("layer.remove")}
              onClick={() => void act(() => api.layerSet({ t: "remove", list, rule }))}
              className="rounded px-2 text-lg leading-none text-muted hover:bg-ground hover:text-danger disabled:opacity-45"
            >
              &times;
            </button>
          </li>
        ))}
      </ul>
    </section>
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
    <section className="mt-5 border-t border-line pt-4">
      <h2 className="mb-2 font-semibold">{t("template.title")}</h2>
      {templates.length === 0 && <p className="text-muted">{t("template.none")}</p>}
      <ul>
        {templates.map((template) => (
          <li key={template.template_id} className="flex items-center gap-2 py-1">
            <span className="min-w-0 flex-1 truncate" title={template.name}>
              {template.name}
              {template === used && <span className="text-xs text-ok"> ({t("template.used")})</span>}
            </span>
            <button
              type="button"
              aria-label={`${t("template.apply")}: ${template.name}`}
              disabled={!mine || template === used}
              onClick={() => void act(() => api.templateApply(template.template_id))}
              className="text-accent hover:underline disabled:no-underline disabled:opacity-45"
            >
              {t("template.apply")}
            </button>
            <button
              type="button"
              aria-label={`${t("template.delete")}: ${template.name}`}
              title={t("template.delete")}
              onClick={() => setDeleting(template)}
              className="rounded px-2 text-lg leading-none text-muted hover:bg-ground hover:text-danger"
            >
              &times;
            </button>
          </li>
        ))}
      </ul>
      <Button
        kind="secondary"
        className="mt-2"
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
  // Without a policy published here the answers of the computers tell what works.
  const noAllow = rights?.may_allow === "none";
  const noAllowlist = rights?.may_allowlist === false;
  const parts = [...new Set(pcs.flatMap((pc) => pc.partial))];
  const failed = pcs.filter((pc) => pc.layer_error !== null);
  // Over the internet a computer takes only templates (6.3.7).
  const templatesOnly = overInternet(snapshot);
  const manual = mine && !templatesOnly;
  return (
    <>
      <Requests snapshot={snapshot} act={act} />
      {parts.length > 0 && (
        <div role="alert" className="mb-4 rounded-md bg-warn/10 p-3 text-warn">
          <p>{t("layer.partial")}</p>
          <ul className="mt-1 list-disc pl-5">
            {parts.map((part) => (
              <li key={part}>
                {t(`layer.part_${part}`)}
                {": "}
                {pcs.filter((pc) => pc.partial.includes(part)).map((pc) => pc.pc_name).join(", ")}
              </li>
            ))}
          </ul>
        </div>
      )}
      {failed.length > 0 && (
        <p role="alert" className="mb-4 rounded-md bg-danger/10 p-3 text-danger">
          {t("layer.failed", {
            list: failed.map((pc) => `${pc.pc_name} (${errorText(pc.layer_error ?? "")})`).join(", "),
          })}
        </p>
      )}
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-base font-semibold">{t("layer.title")}</h2>
        <Button
          kind="secondary"
          disabled={!mine || info === null}
          onClick={() => void act(api.layerClear)}
        >
          {t("layer.clear")}
        </Button>
      </div>
      {!mine && <p className="mt-2 text-muted">{t("layer.need_lesson")}</p>}
      {mine && templatesOnly && (
        <p role="note" className="mt-2 rounded-md bg-warn/10 p-3 text-warn">
          {t("net.templates_only")}
        </p>
      )}
      <SiteField
        list="block"
        disabled={!manual}
        note={layer?.block.some((rule) => rule.includes("/")) ? t("layer.sections") : undefined}
        act={act}
      />
      <SiteField
        list="allow"
        disabled={!manual || noAllow}
        note={noAllow ? t("layer.no_allow") : undefined}
        act={act}
      />
      <Button
        kind={only ? "primary" : "secondary"}
        aria-pressed={only}
        className="mt-3 w-full"
        disabled={!manual || (noAllowlist && !only)}
        onClick={() =>
          void act(() => api.layerSet({ t: "mode", mode: only ? "inherit" : "allowlist" }))
        }
      >
        {t("layer.only")}
      </Button>
      {noAllowlist && <p className="mt-1 text-xs text-muted">{t("layer.no_allowlist")}</p>}
      {only && layer.allow.length === 0 && (
        <p className="mt-2 text-warn">{t("layer.only_empty")}</p>
      )}
      {only && (
        <SiteSets
          disabled={!manual || noAllow}
          onAdd={(domains) =>
            void act(() => api.layerSet({ t: "add", list: "allow", text: domains.join(" ") }))
          }
        />
      )}
      {layer && (
        <>
          <Rules
            title={only ? t("layer.only_list") : t("layer.allowed_list")}
            list="allow"
            rules={layer.allow}
            disabled={!manual}
            act={act}
          />
          <Rules
            title={t("layer.blocked_list")}
            list="block"
            rules={layer.block}
            disabled={!manual}
            act={act}
          />
        </>
      )}
      <Categories snapshot={snapshot} act={act} />
      <Programs snapshot={snapshot} act={act} />
      <Templates snapshot={snapshot} act={act} />
      <section className="mt-5 border-t border-line pt-4">
        <h2 className="mb-2 font-semibold">{t("layer.attempts")}</h2>
        {blocked.length === 0 && <p className="text-muted">{t("layer.no_attempts")}</p>}
        <ul className="max-h-96 overflow-y-auto">
          {blocked.map((b, i) => (
            <li key={`${b.ts_ms} ${b.pc_name} ${b.host} ${i}`} className="border-b border-line py-2 last:border-0">
              <span className="flex justify-between gap-2 text-xs text-muted">
                <span className="truncate">{b.pc_name}</span>
                <span className="tabular-nums">{clock(b.ts_ms)}</span>
              </span>
              <span className="block break-all select-text">{b.host}</span>
              <span className="flex items-start justify-between gap-2">
                <span className="text-xs text-muted">{reasonText(b.rule)}</span>
                <button
                  type="button"
                  aria-label={`${t("layer.add_allow")}: ${b.host}`}
                  disabled={!manual || noAllow || b.rule.startsWith("hard")}
                  onClick={() =>
                    void act(() => api.layerSet({ t: "add", list: "allow", text: b.host }))
                  }
                  className="shrink-0 text-accent hover:underline disabled:no-underline disabled:opacity-45"
                >
                  {t("layer.add_allow")}
                </button>
              </span>
            </li>
          ))}
        </ul>
      </section>
    </>
  );
}
