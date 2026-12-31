// What the pages about sites, programs, files and exams share.
import { Button, errorText, Icon, IconButton, Note, t, TextField, type IconName } from "@linor/ui-kit";
import { useId, useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { categoryText } from "../text";
import { ConfirmModal } from "./ConfirmModal";

/** Runs a command and tells which computers refused it; `tell`: what to say about those that took it. */
export type Act = (action: () => Promise<api.ActionResult[]>, tell?: (count: number) => string) => Promise<boolean>;

/** Computers of the lesson that take no rules written by hand (6.3.7). */
export const overInternet = (snapshot: api.RoomSnapshot): boolean =>
  snapshot.pcs.some((pc) => pc.path === "net");

/** Stopped attempts that are in sight; the rest opens. */
export const ATTEMPTS = 3;

/** The name of a part at the side of a page. */
export const HEAD = "mb-2.5 text-lg leading-tight font-extrabold";

/** A closed program, not a refused site: `base` where the lesson cannot allow it. */
export const isProgram = ({ rule }: api.BlockedInfo): boolean => rule === "app" || rule === "app_base";

export const nameOf = (pc: api.PcInfo): string => pc.student?.name ?? pc.pc_name;

/** One of the two sides of a table, such as "by students" and "by sites". */
export function Tabs<T extends string>({ value, options, onChange }: {
  value: T;
  options: [T, string][];
  onChange: (value: T) => void;
}) {
  return (
    <div className="mt-5.5 flex items-end gap-5.5 border-b-[1.5px] border-ink">
      {options.map(([name, text]) => (
        <button
          key={name}
          type="button"
          aria-pressed={value === name}
          onClick={() => onChange(name)}
          className="h-10 border-b-4 border-transparent px-0.5 font-extrabold text-muted hover:text-ink aria-pressed:border-ink aria-pressed:text-ink"
        >
          {text}
        </button>
      ))}
    </div>
  );
}

export interface RowButton {
  text: string;
  /** What exactly it does, for a mouse and for those who do not see the row. */
  label: string;
  kind?: "primary" | "secondary" | "bare";
  disabled?: boolean;
  onClick: () => void;
}
export interface RowData {
  key: string;
  who: string;
  /** The computer, or how many of them. */
  where?: string;
  what: string;
  says?: string;
  icon?: IconName;
  tone?: "asks" | "stopped" | "closed" | "quiet";
  also?: string;
  title?: string;
  buttons?: RowButton[];
}

const ROW_TONES = {
  asks: ["bg-sun-soft", ""],
  stopped: ["bg-danger-soft", "text-danger-strong"],
  closed: ["", "text-danger-strong"],
  quiet: ["", "text-muted"],
};

/** Who uses what, one line each, and what can be done about it. */
export function Rows({ label, rows }: { label: string; rows: RowData[] }) {
  return (
    <ul aria-label={label}>
      {rows.map(({ key, who, where, what, says, icon, tone, also, title, buttons = [] }) => {
        const [ground, text] = tone ? ROW_TONES[tone] : ["", ""];
        return (
          <li
            key={key}
            className={`-mx-3 grid min-h-11.5 grid-cols-[minmax(0,1.05fr)_minmax(0,1.25fr)_minmax(0,.8fr)_13.5rem] items-center gap-x-4.5 gap-y-1 border-b border-line px-3 py-1.25 leading-tight max-xl:grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)_auto] ${ground}`}
          >
            <span className="min-w-0">
              <strong className="break-words">{who}</strong>
              {where !== undefined && (
                <span className="ml-1.75 inline-block max-w-full truncate align-bottom text-sm text-muted" title={where}>
                  {where}
                </span>
              )}
            </span>
            <span className={`flex min-w-0 items-center gap-2.25 ${text}`} title={title}>
              {icon && <Icon name={icon} className="size-4.5" />}
              <span className="min-w-0 break-words select-text">
                <span className={tone === "quiet" ? "" : "font-bold"}>{what}</span>
                {says !== undefined && <span className="text-[0.90625rem]">{` ${says}`}</span>}
              </span>
            </span>
            <span className="min-w-0 truncate text-[0.90625rem] text-muted max-xl:hidden" title={also}>
              {also}
            </span>
            <span className="flex justify-end gap-1.5">
              {buttons.map((b) => (
                <Button
                  key={b.text}
                  kind={b.kind ?? "bare"}
                  small
                  aria-label={b.label}
                  title={b.label}
                  disabled={b.disabled}
                  className="min-h-9! whitespace-nowrap"
                  onClick={b.onClick}
                >
                  {b.text}
                </Button>
              ))}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

/** Opens the lines about those who have nothing to show. */
export function More({ text, open, onToggle }: { text: string; open: boolean; onToggle: () => void }) {
  return (
    <Button kind="bare" aria-expanded={open} className="-mx-3 px-3!" onClick={onToggle}>
      <Icon name="down" className={`size-4.5 transition-transform ${open ? "rotate-180" : ""}`} />
      {text}
    </Button>
  );
}

/** One field for both lists: what is typed gets allowed or forbidden for the whole class. */
export function AddRule({ title, label, placeholder, options, noAllow, noBlock = false, disabled, act, onAdd, children }: {
  title: string;
  label: string;
  placeholder: string;
  /** What is in use now. */
  options: string[];
  /** Why nothing may be allowed here. */
  noAllow?: string | undefined;
  noBlock?: boolean;
  disabled: boolean;
  act: Act;
  onAdd: (text: string, allow: boolean) => Promise<api.ActionResult[]>;
  children?: ReactNode;
}) {
  const [text, setText] = useState("");
  const [error, setError] = useState<string>();
  const list = useId();
  const empty = disabled || text.trim() === "";
  const add = (allow: boolean) =>
    act(async () => {
      try {
        const results = await onAdd(text.trim(), allow);
        setText("");
        return results;
      } catch (e) {
        const { code, params } = api.toAppError(e);
        if (code !== "bad_rule" && code !== "bad_exe") throw e;
        setError(allow && text.includes("/") ? t("policy.no_path") : errorText(code, params));
        return [];
      }
    });
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    if (!empty && noAllow === undefined) void add(true);
  };
  return (
    <section aria-label={title}>
      <form onSubmit={submit}>
        <TextField
          label={title}
          aria-label={label}
          className="[&>label]:mb-2.5 [&>label]:text-lg [&>label]:leading-tight [&>label]:font-extrabold"
          value={text}
          list={list}
          disabled={disabled}
          placeholder={placeholder}
          hint={text.includes("/") ? t("layer.sections") : noAllow}
          error={error}
          onChange={(value) => {
            setText(value);
            setError(undefined);
          }}
        />
        <datalist id={list}>
          {options.map((option) => (
            <option key={option} value={option} />
          ))}
        </datalist>
        <div className="mt-2 flex gap-2 [&>button]:grow [&>button]:px-2.5">
          <Button type="submit" kind="secondary" small icon="check" disabled={empty || noAllow !== undefined}>
            {t("layer.add_allow")}
          </Button>
          <Button kind="secondary" small icon="ban" disabled={empty || noBlock} onClick={() => void add(false)}>
            {t("rules.forbid")}
          </Button>
        </div>
      </form>
      {children}
    </section>
  );
}

/** What is allowed or forbidden now for the whole class. */
export function RuleList({ title, tone, items, empty, disabled, onRemove }: {
  title: string;
  tone: "green" | "danger";
  /** The rule and what to call it. */
  items: { rule: string; text: string }[];
  empty: string;
  disabled: boolean;
  onRemove: (rule: string) => void;
}) {
  const [line, color] = tone === "green" ? ["border-green", "text-green"] : ["border-danger", "text-danger"];
  return (
    <section aria-label={title}>
      <h2 className={`flex items-center gap-2 border-b-3 pb-2 text-lg leading-tight font-extrabold ${line}`}>
        <Icon name={tone === "green" ? "check" : "ban"} className={`size-5 stroke-[2.4] ${color}`} />
        <span className="flex-1">{title}</span>
        <span className="tabular-nums">{items.length}</span>
      </h2>
      {items.length === 0 && <p className="mt-2.5 text-[0.90625rem] text-muted">{empty}</p>}
      <ul>
        {items.map(({ rule, text }) => (
          <li key={rule} className="flex min-h-10 animate-in items-center gap-2 border-b border-line">
            <span className="min-w-0 flex-1 font-semibold break-words select-text" title={rule}>{text}</span>
            <IconButton
              icon="x"
              label={`${t("layer.remove")}: ${text}`}
              className="-mr-2.25 size-9! text-muted hover:text-danger"
              disabled={disabled}
              onClick={() => onRemove(rule)}
            />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** A part that is needed seldom, closed at first. */
export function Fold({ title, says, children }: { title: string; says?: string | undefined; children: ReactNode }) {
  return (
    <details className="border-b border-line">
      <summary className="flex min-h-12.5 list-none items-center gap-3 text-lg font-extrabold [&::-webkit-details-marker]:hidden">
        <span className="flex-1">{title}</span>
        {says !== undefined && <span className="text-[0.9375rem] font-medium text-muted">{says}</span>}
        <Icon name="down" className="size-4.5" />
      </summary>
      <div className="pb-4">{children}</div>
    </details>
  );
}

/** How long the rules hold, and the way to take all of them back. */
export function RulesEnd({ snapshot, act, onClear }: { snapshot: api.RoomSnapshot; act: Act; onClear?: () => void }) {
  const [asking, setAsking] = useState(false);
  return (
    <div className="mt-auto">
      {snapshot.layer !== null && snapshot.lesson?.mine === true && (
        <Button kind="secondary" small icon="restore" className="mb-3" onClick={() => setAsking(true)}>
          {t("rules.clear")}
        </Button>
      )}
      <p className="text-[0.90625rem] text-muted">{t(snapshot.lesson?.mine ? "rules.help" : "layer.need_lesson")}</p>
      {asking && (
        <ConfirmModal
          title={t("rules.clear")}
          action={t("layer.clear")}
          danger
          onConfirm={() => {
            setAsking(false);
            onClear?.();
            void act(api.layerClear);
          }}
          onClose={() => setAsking(false)}
        >
          <p>{t("layer.clear_confirm")}</p>
        </ConfirmModal>
      )}
    </div>
  );
}

/** What the computers did not take of the rules. */
export function LayerProblems({ pcs }: { pcs: api.PcInfo[] }) {
  // Without a policy published here the answers of the computers tell what works.
  const parts = [...new Set(pcs.flatMap((pc) => pc.partial))];
  return (
    <>
      {parts.length > 0 && (
        <Note role="alert" className="mt-4">
          <p>{t("layer.partial")}</p>
          {parts.map((part) => (
            <p key={part} className="mt-1 text-[0.9375rem] font-normal">
              <strong>{t(`layer.part_${part}`)}:</strong>{" "}
              {pcs.filter((pc) => pc.partial.includes(part)).map((pc) => pc.pc_name).join(", ")}
            </p>
          ))}
        </Note>
      )}
      <FailedLayers pcs={pcs} />
    </>
  );
}

/** Computers that took none of the rules. */
export function FailedLayers({ pcs }: { pcs: api.PcInfo[] }) {
  const failed = pcs.filter((pc) => pc.layer_error !== null);
  if (failed.length === 0) return null;
  return (
    <Note tone="red" role="alert" className="mt-4">
      {t("layer.failed", {
        list: failed.map((pc) => `${pc.pc_name} (${errorText(pc.layer_error ?? "")})`).join(", "),
      })}
    </Note>
  );
}

/** What the rules of the lesson change, in words. */
export function layerTexts(layer: api.LayerInfo["layer"] | undefined): [IconName, string][] {
  if (!layer) return [];
  const closed = [...layer.block, ...layer.block_exe];
  const opened = [...layer.allow, ...layer.open_categories.map(categoryText)];
  const only = layer.mode === "allowlist";
  const all: [IconName, string | false][] = [
    ["web", only && `${t("layer.only")}: ${layer.allow.join(", ") || "0"}`],
    ["ban", closed.length > 0 && t("temp.blocked", { list: closed.join(", ") })],
    ["apps", layer.only_exe && `${t("rules.only_apps")}: ${layer.allow_exe.join(", ") || "0"}`],
    ["web", !only && opened.length > 0 && t("temp.opened", { list: opened.join(", ") })],
    ["run", layer.dev_mode && t("layer.dev_mode")],
  ];
  return all.filter((row): row is [IconName, string] => row[1] !== false);
}
