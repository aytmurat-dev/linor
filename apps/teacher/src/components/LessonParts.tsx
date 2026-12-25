// Parts of the lesson panel: requests of the students, categories and programs.
import { Button, t } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { clock, personText, reasonText } from "../text";

export type Act = (action: () => Promise<api.ActionResult[]>) => Promise<void>;

/** Computers of the lesson that take no rules written by hand (6.3.7). */
export const overInternet = (snapshot: api.RoomSnapshot): boolean =>
  snapshot.pcs.some((pc) => pc.path === "net");

const SECTION = "mt-5 border-t border-line pt-4";

/** Sites that the students ask for (E.5). */
export function Requests({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const { requests, rights } = snapshot;
  const noAllow = rights?.may_allow === "none";
  const templatesOnly = overInternet(snapshot);
  if (requests.length === 0) return null;
  return (
    <section aria-label={t("access.title")} className="mb-4 rounded-md border border-accent bg-accent/5 p-3">
      <h2 className="font-semibold">{`${t("access.title")} (${requests.length})`}</h2>
      {noAllow && <p className="mt-1 text-xs text-muted">{t("layer.no_allow")}</p>}
      {templatesOnly && <p className="mt-1 text-xs text-muted">{t("net.templates_only")}</p>}
      <ul className="max-h-64 overflow-y-auto">
        {requests.map((r) => (
          <li key={`${r.agent_pk} ${r.host}`} className="border-b border-line py-2 last:border-0">
            <span className="flex justify-between gap-2 text-xs text-muted">
              <span className="truncate">{r.pc_name}</span>
              <span className="tabular-nums">{clock(r.ts_ms)}</span>
            </span>
            <span className="flex items-start justify-between gap-2">
              <span className="min-w-0 break-all select-text">{r.host}</span>
              <button
                type="button"
                aria-label={`${t("layer.add_allow")}: ${r.pc_name}, ${r.host}`}
                disabled={noAllow || templatesOnly || r.hard !== null}
                onClick={() => void act(() => api.layerSet({ t: "add", list: "allow", text: r.host }))}
                className="shrink-0 text-accent hover:underline disabled:no-underline disabled:opacity-45"
              >
                {t("layer.add_allow")}
              </button>
            </span>
            {r.hard !== null && <span className="text-xs text-muted">{reasonText(r.hard)}</span>}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** Students who call the teacher, the first one on top (7.7.4). */
export function Hands({ pcs }: { pcs: api.PcInfo[] }) {
  const up = pcs.filter((pc) => pc.hand_ms !== null).sort((a, b) => (a.hand_ms ?? 0) - (b.hand_ms ?? 0));
  if (up.length === 0) return null;
  return (
    <section aria-label={t("hand.title")} className="mb-4 rounded-md border border-warn bg-warn/5 p-3">
      <h2 className="font-semibold">{`${t("hand.title")} (${up.length})`}</h2>
      <ol className="mt-1 max-h-48 list-decimal overflow-y-auto pl-5">
        {up.map((pc) => (
          <li key={pc.agent_pk}>
            {personText(pc)} <span className="text-xs text-muted tabular-nums">{clock(pc.hand_ms ?? 0)}</span>
          </li>
        ))}
      </ol>
    </section>
  );
}

/** Blocked categories that the teacher may open (5.4.9). */
export function Categories({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const mine = snapshot.lesson?.mine === true && !overInternet(snapshot);
  const opened = snapshot.layer?.layer.open_categories ?? [];
  const names = snapshot.rights?.may_open_categories ?? [];
  if (names.length === 0) return null;
  return (
    <section aria-label={t("layer.categories")} className={SECTION}>
      <h2 className="mb-2 font-semibold">{t("layer.categories")}</h2>
      <div className="flex flex-wrap gap-2">
        {names.map((name) => {
          const open = opened.includes(name);
          return (
            <Button
              key={name}
              kind={open ? "primary" : "secondary"}
              aria-pressed={open}
              disabled={!mine}
              onClick={() => void act(() => api.layerSet({ t: "category", name, open: !open }))}
            >
              {`${name}: ${t(open ? "layer.category_open" : "layer.category_closed")}`}
            </Button>
          );
        })}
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
    <section aria-label={t("layer.programs")} className={SECTION}>
      <h2 className="mb-2 font-semibold">{t("layer.programs")}</h2>
      <div className="flex gap-2">
        <select
          aria-label={t("layer.block_exe")}
          value={name}
          disabled={!mine || choices.length === 0}
          onChange={(e) => setChosen(e.target.value)}
          className="min-w-0 flex-1 rounded-md border border-field bg-white px-2 py-1.5 disabled:bg-ground"
        >
          {choices.map((choice) => (
            <option key={choice}>{choice}</option>
          ))}
        </select>
        <Button
          kind="secondary"
          disabled={!mine || name === ""}
          onClick={() => void act(() => api.layerSet({ t: "exe", name, block: true }))}
        >
          {t("layer.block_exe")}
        </Button>
      </div>
      <p className="mt-1 text-xs text-muted">
        {t(choices.length === 0 ? "layer.no_programs" : "layer.exe_help")}
      </p>
      {denied.length > 0 && (
        <ul aria-label={t("layer.blocked_programs")} className="mt-2 max-h-48 overflow-y-auto">
          {denied.map((exe) => (
            <li key={exe} className="flex items-center gap-2 border-b border-line py-1 last:border-0">
              <span className="min-w-0 flex-1 break-all select-text">{exe}</span>
              <button
                type="button"
                disabled={!mine}
                aria-label={`${t("layer.remove")}: ${exe}`}
                title={t("layer.remove")}
                onClick={() => void act(() => api.layerSet({ t: "exe", name: exe, block: false }))}
                className="rounded px-2 text-lg leading-none text-muted hover:bg-ground hover:text-danger disabled:opacity-45"
              >
                &times;
              </button>
            </li>
          ))}
        </ul>
      )}
      <Button
        kind={devMode ? "primary" : "secondary"}
        aria-pressed={devMode}
        className="mt-3 w-full"
        disabled={!mine || (noDevMode && !devMode)}
        onClick={() => void act(() => api.layerSet({ t: "dev_mode", on: !devMode }))}
      >
        {t("layer.dev_mode")}
      </Button>
      <p className="mt-1 text-xs text-muted">
        {t(noDevMode ? "layer.no_dev_mode" : "layer.dev_mode_help")}
        {!noDevMode && rights?.applocker === false && ` ${t("layer.dev_mode_idle")}`}
      </p>
    </section>
  );
}
