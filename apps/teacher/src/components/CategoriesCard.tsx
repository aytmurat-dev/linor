import type { CategoryLevel } from "@linor/proto";
import { Button, Card, errorText, t, TextField } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";

const MAX_NAME = 32;
const LEVELS: CategoryLevel[] = ["off", "block", "hard"];
const HEAD = "py-1.5 pr-3 text-left text-xs font-normal text-muted";
const CELL = "py-1.5 pr-3 align-middle";

/** A text file becomes a category (5.4.7). */
function ImportModal({ onDone, onClose }: { onDone: () => void; onClose: () => void }) {
  const { run, notify } = useStore();
  const [path, setPath] = useState<string>();
  const [name, setName] = useState("");
  const [error, setError] = useState<string>();
  const [working, setWorking] = useState(false);

  const choose = () =>
    run(async () => {
      setPath((await api.chooseRuleFile()) ?? path);
      setError(undefined);
    });
  const save = async () => {
    if (path === undefined) return;
    setWorking(true);
    try {
      const { name: saved, domains, bad } = await api.listImport(path, name);
      notify(t("lists.imported", { name: saved, domains, bad }));
      onDone();
    } catch (e) {
      const { code, params } = api.toAppError(e);
      setError(errorText(code, params));
      setWorking(false);
    }
  };
  return (
    <ConfirmModal
      title={t("lists.import")}
      action={working ? t("common.wait") : t("common.save")}
      disabled={working || path === undefined || name.trim() === ""}
      onConfirm={() => void save()}
      onClose={onClose}
    >
      <p>{t("lists.import_help")}</p>
      <p className="mt-2 text-muted">{t("lists.sources_hint")}</p>
      <div className="mt-4 flex items-center gap-3">
        <Button kind="secondary" disabled={working} onClick={() => void choose()}>
          {t("lists.choose")}
        </Button>
        <span className="min-w-0 flex-1 text-muted break-all">{path ?? t("lists.no_file")}</span>
      </div>
      <TextField
        className="mt-4"
        label={t("lists.name")}
        value={name}
        maxLength={MAX_NAME}
        placeholder="adult"
        error={error}
        onChange={(value) => {
          setName(value);
          setError(undefined);
        }}
      />
    </ConfirmModal>
  );
}

/** Level of every category list (5.4.6). */
export function CategoriesCard({ lists, categories, mayOpen, onChange, onImported }: {
  lists: api.ListInfo[];
  categories: Record<string, CategoryLevel>;
  mayOpen: string[];
  onChange: (categories: Record<string, CategoryLevel>, mayOpen: string[]) => void;
  onImported: () => void;
}) {
  const [importing, setImporting] = useState(false);
  // The policy may name a list that only another administrator has.
  const names = [...new Set([...lists.map((l) => l.name), ...Object.keys(categories)])].sort();
  const without = (name: string) => mayOpen.filter((n) => n !== name);
  return (
    <Card title={t("lists.title")}>
      <p className="mb-2 text-xs text-muted">{t("lists.help")}</p>
      <table className="w-full max-w-3xl">
        <thead>
          <tr>
            <th className={HEAD}>{t("lists.name")}</th>
            <th className={HEAD}>{t("lists.domains")}</th>
            <th className={HEAD}>{t("lists.level")}</th>
            <th className={HEAD}>{t("lists.may_open")}</th>
          </tr>
        </thead>
        <tbody>
          {names.map((name) => {
            const list = lists.find((l) => l.name === name);
            const level = categories[name] ?? "off";
            return (
              <tr key={name} className="border-t border-line">
                <td className={`${CELL} font-medium`}>
                  {`${name} `}
                  {list?.builtin && (
                    <span className="font-normal text-muted">({t("lists.builtin")})</span>
                  )}
                </td>
                <td className={`${CELL} tabular-nums`}>
                  {list ? list.domains : <span className="text-warn">{t("lists.missing")}</span>}
                </td>
                <td className={CELL}>
                  <select
                    aria-label={`${t("lists.level")}: ${name}`}
                    value={level}
                    onChange={(e) => {
                      const next = e.target.value as CategoryLevel;
                      // Only a blocked category can be opened in a lesson (F.4).
                      const open = next === "block" ? mayOpen : without(name);
                      onChange({ ...categories, [name]: next }, open);
                    }}
                    className="rounded-md border border-field bg-white px-2 py-1"
                  >
                    {LEVELS.map((l) => (
                      <option key={l} value={l}>
                        {t(`lists.level_${l}`)}
                      </option>
                    ))}
                  </select>
                </td>
                <td className={CELL}>
                  <input
                    type="checkbox"
                    aria-label={`${t("lists.may_open")}: ${name}`}
                    disabled={level !== "block"}
                    checked={level === "block" && mayOpen.includes(name)}
                    onChange={(e) =>
                      onChange(categories, e.target.checked ? [...without(name), name] : without(name))
                    }
                  />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {lists.every((l) => l.builtin) && <p className="mt-3 text-sm text-warn">{t("lists.no_adult")}</p>}
      <Button kind="secondary" className="mt-3" onClick={() => setImporting(true)}>
        {t("lists.import")}
      </Button>
      {importing && (
        <ImportModal
          onDone={() => {
            setImporting(false);
            onImported();
          }}
          onClose={() => setImporting(false)}
        />
      )}
    </Card>
  );
}
