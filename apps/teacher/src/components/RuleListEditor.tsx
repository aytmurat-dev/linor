import { Button, errorText, Icon, IconButton, type IconName, Modal, Segments, t } from "@linor/ui-kit";
import { useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { SiteSets } from "./SiteSets";

const MAX_RULES = 5_000;
/** A longer list is narrowed with the search. */
const SHOWN = 200;
/** A list that is not seen at a glance is searched. */
const SEARCHED = 10;

export const LISTS = ["hard", "block", "allow"] as const;
const LOOKS: Record<api.RuleList, [string, IconName]> = {
  hard: ["border-danger", "lock"],
  block: ["border-sun", "ban"],
  allow: ["border-green", "check"],
};

const refusal = (code: string) => errorText(code, { max: MAX_RULES });

/** One list of rules (2.7.4). The rules are kept sorted, so their order never matters. */
export function RuleListEditor({ list, rules, onChange }: {
  list: api.RuleList;
  rules: string[];
  onChange: (rules: string[]) => void;
}) {
  const [text, setText] = useState("");
  const [error, setError] = useState<string>();
  const [search, setSearch] = useState("");
  const [working, setWorking] = useState(false);

  const insert = (added: string[]) => onChange([...rules, ...added].sort());
  const add = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (text.trim() === "" || working) return;
    setWorking(true);
    try {
      const rule = await api.ruleNormalize(text);
      if (list === "allow" && rule.includes("/")) setError(t("policy.no_path"));
      else if (rules.includes(rule)) setError(t("policy.rule_duplicate"));
      else if (rules.length >= MAX_RULES) setError(refusal("too_many_rules"));
      else {
        insert([rule]);
        setText("");
      }
    } catch (e) {
      setError(refusal(api.toAppError(e).code));
    }
    setWorking(false);
  };

  const name = t(`policy.${list}`);
  const [line, icon] = LOOKS[list];
  const searched = rules.length > SEARCHED;
  const found = searched ? rules.filter((r) => r.includes(search.trim().toLowerCase())) : rules;
  return (
    <section>
      <h3 className={`mb-2 flex items-center gap-2 border-b-3 pb-2 text-lg leading-tight font-extrabold ${line}`}>
        <Icon name={icon} />
        {name}
        {searched && <span className="ml-auto font-normal text-muted tabular-nums">{rules.length}</span>}
      </h3>
      <p className="mb-3 text-sm text-muted">{t(`policy.${list}_help`)}</p>
      {searched && (
        <input
          type="search"
          aria-label={`${name}: ${t("policy.search")}`}
          placeholder={t("policy.search")}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          className="mb-1 h-10 w-full rounded-md border-[1.5px] border-field bg-white px-3"
        />
      )}
      <ul className="max-h-64 overflow-y-auto">
        {found.slice(0, SHOWN).map((rule) => (
          <li key={rule} className="flex items-center gap-2 border-b border-line py-0.5">
            <span className="min-w-0 flex-1 break-all select-text">{rule}</span>
            <IconButton
              icon="x"
              label={`${t("policy.delete")}: ${rule}`}
              className="text-muted hover:text-danger"
              onClick={() => onChange(rules.filter((r) => r !== rule))}
            />
          </li>
        ))}
      </ul>
      {searched && found.length === 0 && <p className="mt-2 text-muted">{t("policy.empty")}</p>}
      {found.length > SHOWN && (
        <p className="mt-2 text-xs text-muted">{t("policy.more", { count: found.length - SHOWN })}</p>
      )}
      <form onSubmit={(e) => void add(e)} className="mt-2.5 flex gap-1.5">
        <input
          aria-label={t("policy.rule_of", { list: name })}
          aria-invalid={error !== undefined}
          value={text}
          placeholder="example.com"
          onChange={(e) => {
            setText(e.target.value);
            setError(undefined);
          }}
          className="h-11 w-full min-w-0 flex-1 rounded-md border-[1.5px] border-field bg-white px-3 aria-invalid:border-danger"
        />
        <Button
          type="submit"
          kind="secondary"
          icon="plus"
          className="shrink-0 px-3!"
          aria-label={`${t("policy.add")}: ${name}`}
          disabled={text.trim() === "" || working}
        />
      </form>
      {error !== undefined && <p className="mt-1.5 text-xs font-semibold text-danger">{error}</p>}
      {list === "allow" && (
        <SiteSets
          disabled={working}
          onAdd={(domains) => {
            const added = domains.filter((domain) => !rules.includes(domain));
            if (rules.length + added.length > MAX_RULES) setError(refusal("too_many_rules"));
            else insert(added);
          }}
        />
      )}
    </section>
  );
}

const COUNTS = [
  ["policy.import_added", "text-ok"],
  ["policy.import_same", "text-ink"],
  ["policy.import_bad", "text-danger"],
] as const;

/** Rules from a text file go into one of the lists; then what came of it. */
export function RuleImport({ lists, onAdd, onClose }: {
  lists: Record<api.RuleList, string[]>;
  onAdd: (list: api.RuleList, rules: string[]) => void;
  onClose: () => void;
}) {
  const run = useStore((s) => s.run);
  const [list, setList] = useState<api.RuleList>("block");
  const [done, setDone] = useState<api.Imported>();
  const [working, setWorking] = useState(false);
  const read = async () => {
    setWorking(true);
    await run(async () => {
      const path = await api.chooseRuleFile();
      if (path === null) return;
      const result = await api.policyImportRules(path, list, lists[list]);
      if (result.rules.length > 0) onAdd(list, result.rules);
      setDone(result);
    });
    setWorking(false);
  };
  if (done === undefined)
    return (
      <ConfirmModal
        title={t("policy.import")}
        action={t("lists.choose")}
        disabled={working}
        onConfirm={() => void read()}
        onClose={onClose}
      >
        <Segments
          label={t("policy.import_to")}
          value={list}
          options={LISTS.map((l) => ({ value: l, text: t(`policy.${l}`) }))}
          onChange={setList}
        />
        <p className="mt-3">{t("policy.import_help")}</p>
      </ConfirmModal>
    );
  const more = done.bad - done.bad_lines.length;
  return (
    <Modal
      title={t("policy.imported")}
      onClose={onClose}
      footer={
        <Button kind="secondary" onClick={onClose}>
          {t("common.close")}
        </Button>
      }
    >
      <dl className="grid grid-cols-3 gap-2">
        {COUNTS.map(([key, color], i) => (
          <div key={key} className="flex flex-col-reverse justify-end">
            <dt className="text-sm">{t(key)}</dt>
            <dd className={`font-tall text-5xl leading-none font-extrabold tabular-nums ${color}`}>
              {[done.rules.length, done.duplicates, done.bad][i]}
            </dd>
          </div>
        ))}
      </dl>
      {done.bad > 0 && (
        <p className="mt-3">
          {t("policy.import_lines", { list: done.bad_lines.join(", ") + (more > 0 ? ", …" : "") })}
        </p>
      )}
    </Modal>
  );
}
