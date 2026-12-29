import { Button, errorText, IconButton, t, TextField } from "@linor/ui-kit";
import { useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { SiteSets } from "./SiteSets";

const MAX_RULES = 5_000;
/** A longer list is narrowed with the search. */
const SHOWN = 200;

const LINES = { hard: "border-danger", block: "border-sun", allow: "border-green" };

/** One list of rules (2.7.4). The rules are kept sorted, so their order never matters. */
export function RuleListEditor({ list, rules, onChange }: {
  list: api.RuleList;
  rules: string[];
  onChange: (rules: string[]) => void;
}) {
  const { run, notify } = useStore();
  const [text, setText] = useState("");
  const [error, setError] = useState<string>();
  const [search, setSearch] = useState("");
  const [working, setWorking] = useState(false);

  const insert = (added: string[]) => onChange([...rules, ...added].sort());
  const refuse = (code: string) => setError(errorText(code, { max: MAX_RULES }));
  const add = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (text.trim() === "" || working) return;
    setWorking(true);
    try {
      const rule = await api.ruleNormalize(text);
      if (list === "allow" && rule.includes("/")) setError(t("policy.no_path"));
      else if (rules.includes(rule)) setError(t("policy.rule_duplicate"));
      else if (rules.length >= MAX_RULES) refuse("too_many_rules");
      else {
        insert([rule]);
        setText("");
      }
    } catch (e) {
      refuse(api.toAppError(e).code);
    }
    setWorking(false);
  };
  const importFile = async () => {
    setWorking(true);
    await run(async () => {
      const path = await api.chooseRuleFile();
      if (path === null) return;
      const done = await api.policyImportRules(path, list, rules);
      if (done.rules.length > 0) insert(done.rules);
      const { duplicates, bad } = done;
      notify(t("policy.imported", { added: done.rules.length, duplicates, bad }));
    });
    setWorking(false);
  };

  const found = rules.filter((r) => r.includes(search.trim().toLowerCase()));
  return (
    <section>
      <h3 className={`mb-2 border-b-3 pb-2 text-lg leading-tight font-extrabold ${LINES[list]}`}>
        {`${t(`policy.${list}`)} (${rules.length})`}
      </h3>
      <p className="mb-3 text-xs text-muted">{t(`policy.${list}_help`)}</p>
      <form onSubmit={(e) => void add(e)}>
        <TextField
          label={t("policy.rule")}
          value={text}
          error={error}
          placeholder="example.com"
          onChange={(value) => {
            setText(value);
            setError(undefined);
          }}
        />
        <div className="mt-2 flex flex-wrap gap-2">
          <Button type="submit" small icon="plus" disabled={text.trim() === "" || working}>
            {t("policy.add")}
          </Button>
          <Button kind="secondary" small icon="file" disabled={working} onClick={() => void importFile()}>
            {t("policy.import")}
          </Button>
        </div>
      </form>
      {list === "allow" && (
        <SiteSets
          disabled={working}
          onAdd={(domains) => {
            const added = domains.filter((domain) => !rules.includes(domain));
            if (rules.length + added.length > MAX_RULES) refuse("too_many_rules");
            else insert(added);
          }}
        />
      )}
      {rules.length > 0 && (
        <input
          type="search"
          aria-label={t("policy.search")}
          placeholder={t("policy.search")}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          className="mt-3 h-10 w-full rounded-md border-[1.5px] border-field bg-white px-3"
        />
      )}
      <ul className="mt-2 max-h-64 overflow-y-auto">
        {found.slice(0, SHOWN).map((rule) => (
          <li key={rule} className="flex items-center gap-2 border-b border-line py-0.5">
            <span className="min-w-0 flex-1 font-semibold break-all select-text">{rule}</span>
            <IconButton
              icon="x"
              label={`${t("policy.delete")}: ${rule}`}
              className="text-muted hover:text-danger"
              onClick={() => onChange(rules.filter((r) => r !== rule))}
            />
          </li>
        ))}
      </ul>
      {found.length === 0 && <p className="mt-2 text-muted">{t("policy.empty")}</p>}
      {found.length > SHOWN && (
        <p className="mt-2 text-xs text-muted">{t("policy.more", { count: found.length - SHOWN })}</p>
      )}
    </section>
  );
}
