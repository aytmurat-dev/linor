import type { CategoryLevel } from "@linor/proto";
import { Button, Card, errorText, Segments, t, TextField } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { Check } from "./Check";
import { ConfirmModal } from "./ConfirmModal";
import { categoryText } from "../text";

const MAX_NAME = 32;
const LEVELS: CategoryLevel[] = ["off", "block", "hard"];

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
      title={t("lists.import_title")}
      action={working ? t("common.wait") : t("lists.import_do")}
      disabled={working || path === undefined || name.trim() === ""}
      onConfirm={() => void save()}
      onClose={onClose}
    >
      <p>{t("lists.import_help")}</p>
      <p className="mt-2 text-muted">{t("lists.sources_hint")}</p>
      <div className="mt-4 flex items-center gap-3">
        <Button kind="secondary" disabled={working} onClick={() => void choose()}>
          {t(path === undefined ? "lists.choose" : "students.import_other")}
        </Button>
        <span className="min-w-0 flex-1 text-muted break-all">{path ?? t("lists.no_file")}</span>
      </div>
      <TextField
        className="mt-4"
        label={t("lists.name")}
        value={name}
        maxLength={MAX_NAME}
        placeholder="reklama"
        hint={t("lists.name_hint")}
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
    <Card title={t("lists.title")} help={t("lists.help")}>
      <ul className="border-t border-line">
        {names.map((name) => {
          const list = lists.find((l) => l.name === name);
          const level = categories[name] ?? "off";
          return (
            <li key={name} className="flex flex-wrap items-center gap-x-5 gap-y-2 border-b border-line py-2">
              <div className="min-w-0 flex-1 basis-60">
                <span title={list && t("lists.domains", { count: list.domains })}>{categoryText(name)}</span>
                {!list && <span className="block text-sm text-warn">{t("lists.missing")}</span>}
                {level === "block" && (
                  <div className="mt-1 text-sm text-muted">
                    <Check
                      label={t("lists.may_open")}
                      name={`${t("lists.may_open")}: ${categoryText(name)}`}
                      on={mayOpen.includes(name)}
                      onChange={(on) => onChange(categories, on ? [...without(name), name] : without(name))}
                    />
                  </div>
                )}
              </div>
              <Segments
                label={`${t("lists.level")}: ${categoryText(name)}`}
                value={level}
                options={LEVELS.map((l) => ({ value: l, text: t(`lists.level_${l}`), danger: l === "hard" }))}
                onChange={(next) =>
                  // Only a blocked category can be opened in a lesson (F.4).
                  onChange({ ...categories, [name]: next }, next === "block" ? mayOpen : without(name))
                }
              />
            </li>
          );
        })}
      </ul>
      {lists.every((l) => l.builtin) && <p className="mt-3 text-sm text-warn">{t("lists.no_adult")}</p>}
      <Button kind="secondary" small icon="plus" className="mt-4" onClick={() => setImporting(true)}>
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
