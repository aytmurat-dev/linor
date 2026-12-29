// Parts of the lesson panel: requests of the students, categories and programs.
import { Button, errorText, Icon, IconButton, SelectField, t } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { clock, reasonText } from "../text";

export type Act = (action: () => Promise<api.ActionResult[]>) => Promise<void>;

/** Computers of the lesson that take no rules written by hand (6.3.7). */
export const overInternet = (snapshot: api.RoomSnapshot): boolean =>
  snapshot.pcs.some((pc) => pc.path === "net");

/** The name of a part of a page. */
export const HEAD = "mb-3 text-xl leading-tight font-extrabold";

const ROW = "flex gap-3 border-t border-line py-3.5 first:border-t-[1.5px] first:border-ink";

/** Sites that the students ask for (E.5): rows of a list. */
export function Requests({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const { pcs, requests, rights } = snapshot;
  const noAllow = rights?.may_allow === "none";
  const templatesOnly = overInternet(snapshot);
  return (
    <>
      {requests.map((r) => (
        <li key={`${r.agent_pk} ${r.host}`} className={`${ROW} animate-in`}>
          <Icon name="web" className="size-5.5" />
          <div className="min-w-0 flex-1">
            <p>
              <strong>{pcs.find((pc) => pc.agent_pk === r.agent_pk)?.student?.name ?? r.pc_name}</strong> {t("waiting.site")}
            </p>
            <p className="mt-0.5 text-lg font-bold break-all select-text">{r.host}</p>
            {r.hard !== null ? (
              <p className="text-xs text-muted">{reasonText(r.hard)}</p>
            ) : noAllow || templatesOnly ? (
              <p className="text-xs text-muted">{t(noAllow ? "layer.no_allow" : "net.templates_only")}</p>
            ) : (
              <Button
                small
                className="mt-2.5"
                aria-label={`${t("layer.add_allow")}: ${r.pc_name}, ${r.host}`}
                onClick={() => void act(() => api.layerSet({ t: "add", list: "allow", text: r.host }))}
              >
                {t("layer.add_allow")}
              </Button>
            )}
          </div>
        </li>
      ))}
    </>
  );
}

/** What the computers did not take of the rules: rows of a list. */
export function LayerProblems({ pcs }: { pcs: api.PcInfo[] }) {
  // Without a policy published here the answers of the computers tell what works.
  const parts = [...new Set(pcs.flatMap((pc) => pc.partial))];
  const failed = pcs.filter((pc) => pc.layer_error !== null);
  return (
    <>
      {parts.length > 0 && (
        <li role="alert" className={ROW}>
          <Icon name="warn" className="size-5.5 text-warn" />
          <div className="min-w-0 flex-1">
            <p>{t("layer.partial")}</p>
            {parts.map((part) => (
              <p key={part} className="mt-1 text-[0.9375rem]">
                <strong>{t(`layer.part_${part}`)}:</strong>{" "}
                {pcs.filter((pc) => pc.partial.includes(part)).map((pc) => pc.pc_name).join(", ")}
              </p>
            ))}
          </div>
        </li>
      )}
      {failed.length > 0 && (
        <li role="alert" className={ROW}>
          <Icon name="warn" className="size-5.5 text-danger" />
          <p className="min-w-0 flex-1">
            {t("layer.failed", {
              list: failed.map((pc) => `${pc.pc_name} (${errorText(pc.layer_error ?? "")})`).join(", "),
            })}
          </p>
        </li>
      )}
    </>
  );
}

/**
 * Whoever and whatever waits for the teacher: raised hands, the first one on top (7.7.4), sites
 * that the students ask for (E.5), and what does not work.
 */
export function Waiting({ snapshot, act, onPick }: {
  snapshot: api.RoomSnapshot;
  act: Act;
  onPick: (pk: string) => void;
}) {
  const { pcs, requests } = snapshot;
  const hands = pcs.filter((pc) => pc.hand_ms !== null).sort((a, b) => (a.hand_ms ?? 0) - (b.hand_ms ?? 0));
  const broken = pcs.filter((pc) => pc.online && pc.problems.length > 0);
  const refused = pcs.some((pc) => pc.partial.length > 0 || pc.layer_error !== null);
  const nobody = hands.length + requests.length + broken.length === 0 && !refused;
  return (
    <section aria-label={t("waiting.title")}>
      <h2 className="mb-2 text-xl leading-tight font-extrabold">{t("waiting.title")}</h2>
      {nobody && <p className="border-t-[1.5px] border-ink pt-3.5 text-muted">{t("waiting.nobody")}</p>}
      <ul>
        {hands.map((pc) => (
          <li key={pc.agent_pk} className={`${ROW} animate-in`}>
            <Icon name="hand" className="size-5.5" />
            <div className="min-w-0 flex-1">
              <p>
                <strong>{pc.student?.name ?? pc.pc_name}</strong> {t("waiting.hand")}
              </p>
              <p className="text-xs text-muted tabular-nums">
                {pc.student && `${pc.pc_name}, `}
                {clock(pc.hand_ms ?? 0).slice(0, 5)}
              </p>
              <button
                type="button"
                onClick={() => onPick(pc.agent_pk)}
                className="mt-1.5 rounded-sm text-[0.9375rem] font-bold text-link underline underline-offset-3"
              >
                {t("waiting.pick")}
              </button>
            </div>
          </li>
        ))}
        <Requests snapshot={snapshot} act={act} />
        {broken.map((pc) => (
          <li key={pc.agent_pk} className={ROW}>
            <Icon name="warn" className="size-5.5 text-danger" />
            <p className="min-w-0 flex-1">
              <strong>{pc.pc_name}:</strong> {pc.problems.map((code) => t(`problem.${code}`)).join(", ")}
            </p>
          </li>
        ))}
        <LayerProblems pcs={pcs} />
      </ul>
    </section>
  );
}

/** Everything that ends when the teacher goes out of the room. */
export function Changes({ snapshot }: { snapshot: api.RoomSnapshot }) {
  const { pcs } = snapshot;
  const layer = snapshot.layer?.layer;
  const locked = pcs.filter((pc) => pc.locked).length;
  const muted = pcs.filter((pc) => pc.muted).length;
  const closed = [...(layer?.block ?? []), ...(layer?.block_exe ?? [])];
  const opened = [...(layer?.allow ?? []), ...(layer?.open_categories ?? [])];
  const only = layer?.mode === "allowlist";
  const all: (string | false)[] = [
    only && `${t("layer.only")}: ${layer.allow.join(", ") || "0"}`,
    closed.length > 0 && t("temp.blocked", { list: closed.join(", ") }),
    !only && opened.length > 0 && t("temp.opened", { list: opened.join(", ") }),
    layer?.dev_mode === true && t("layer.dev_mode"),
    locked > 0 && t("temp.locked", { count: locked }),
    muted > 0 && t("temp.muted", { count: muted }),
  ];
  const list = all.filter((text) => text !== false);
  if (list.length === 0) return null;
  return (
    <section aria-label={t("temp.title")}>
      <h2 className="mb-1.5 text-xl leading-tight font-extrabold">{t("temp.title")}</h2>
      <ul>
        {list.map((text) => (
          <li key={text} className="line-clamp-3 animate-in border-t border-line py-2 break-words">
            {text}
          </li>
        ))}
      </ul>
      <p className="mt-1 text-xs text-muted">{t("temp.help")}</p>
    </section>
  );
}

const X = "text-muted hover:text-danger";

/** Blocked categories that the teacher may open (5.4.9). */
export function Categories({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const mine = snapshot.lesson?.mine === true && !overInternet(snapshot);
  const opened = snapshot.layer?.layer.open_categories ?? [];
  const names = snapshot.rights?.may_open_categories ?? [];
  if (names.length === 0) return null;
  return (
    <section aria-label={t("layer.categories")}>
      <h2 className={HEAD}>{t("layer.categories")}</h2>
      <div className="border-t border-line">
        {names.map((name) => (
          <label key={name} className="flex min-h-12 items-center gap-3 border-b border-line">
            <span className="flex-1 font-semibold">{name}</span>
            <span className="text-xs text-muted">{t(opened.includes(name) ? "layer.category_open" : "layer.category_closed")}</span>
            <input
              type="checkbox"
              aria-label={name}
              checked={opened.includes(name)}
              disabled={!mine}
              onChange={(e) => void act(() => api.layerSet({ t: "category", name, open: e.target.checked }))}
            />
          </label>
        ))}
      </div>
    </section>
  );
}

/** Programs closed during the lesson and the programming mode (5.6.11). */
export function Programs({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const { lesson, layer: info, rights, programs } = snapshot;
  const mine = lesson?.mine === true && !overInternet(snapshot);
  const denied = info?.layer.block_exe ?? [];
  const devMode = info?.layer.dev_mode === true;
  const noDevMode = rights?.may_dev_mode === false;
  const choices = programs.filter((name) => !denied.includes(name));
  const [chosen, setChosen] = useState("");
  const name = choices.includes(chosen) ? chosen : (choices[0] ?? "");
  return (
    <>
      <section aria-label={t("layer.block_exe")}>
        <h2 className={HEAD}>{t("layer.block_exe")}</h2>
        {denied.length > 0 && (
          <ul aria-label={t("layer.blocked_programs")} className="mb-4 border-t border-line">
            {denied.map((exe) => (
              <li key={exe} className="flex items-center gap-2 border-b border-line py-0.5">
                <span className="min-w-0 flex-1 font-semibold break-all select-text">{exe}</span>
                <IconButton
                  icon="x"
                  label={`${t("layer.remove")}: ${exe}`}
                  className={X}
                  disabled={!mine}
                  onClick={() => void act(() => api.layerSet({ t: "exe", name: exe, block: false }))}
                />
              </li>
            ))}
          </ul>
        )}
        <div className="flex items-end gap-2">
          <SelectField
            className="min-w-0 flex-1"
            label={t("tools.program")}
            value={name}
            disabled={!mine || choices.length === 0}
            options={choices.map((choice) => ({ value: choice, text: choice }))}
            onChange={setChosen}
          />
          <Button
            kind="secondary"
            icon="ban"
            disabled={!mine || name === ""}
            onClick={() => void act(() => api.layerSet({ t: "exe", name, block: true }))}
          >
            {t("layer.block_exe")}
          </Button>
        </div>
        <p className="mt-2 text-xs text-muted">{t(choices.length === 0 ? "layer.no_programs" : "layer.exe_help")}</p>
      </section>
      <section aria-label={t("layer.dev_mode")}>
        <label className="flex items-center gap-3 text-xl leading-tight font-extrabold">
          <input
            type="checkbox"
            checked={devMode}
            disabled={!mine || (noDevMode && !devMode)}
            onChange={() => void act(() => api.layerSet({ t: "dev_mode", on: !devMode }))}
          />
          {t("layer.dev_mode")}
        </label>
        <p className="mt-2 text-xs text-muted">
          {t(noDevMode ? "layer.no_dev_mode" : "layer.dev_mode_help")}
          {!noDevMode && rights?.applocker === false && ` ${t("layer.dev_mode_idle")}`}
        </p>
      </section>
    </>
  );
}
