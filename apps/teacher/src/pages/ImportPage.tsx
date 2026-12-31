import { Button, t } from "@linor/ui-kit";
import { useState } from "react";
import type { ImportResult } from "../api";
import { Check } from "../components/Check";
import { PageHead } from "../components/PageHead";

/** What a file of the students looks like (7.1.3). */
export function FileShape() {
  return (
    <section className="mt-8 grid gap-x-8 gap-y-4 rounded-lg bg-ground px-5.5 py-5 md:grid-cols-2">
      <div>
        <h2 className="text-xl leading-tight font-extrabold">{t("students.file_title")}</h2>
        <p className="mt-1.5">{t("students.file_text")}</p>
      </div>
      <pre className="overflow-x-auto rounded-md bg-white px-4 py-3 font-mono leading-relaxed select-text">
        {"8-B;Abdullayev Islom\n8-B;Karimova Zarina\n9-V;Tursunov Jamshid"}
      </pre>
    </section>
  );
}

const TONES = { green: "bg-ok-soft", grey: "bg-sunk", red: "bg-danger-soft" };

function Count({ tone, count, text }: { tone: keyof typeof TONES; count: number; text: string }) {
  return (
    <p className={`mb-3 flex items-end gap-3 rounded-lg px-4.5 py-3.5 font-semibold ${TONES[tone]}`}>
      <strong className="font-tall text-5xl leading-[0.85] font-extrabold tabular-nums">{count}</strong> {text}
    </p>
  );
}

/** What the file would change; nothing is written before the answer. */
export function ImportPage({ name, result, working, onOther, onAdd, onClose }: {
  /** Of the file. */
  name: string;
  result: ImportResult;
  working: boolean;
  onOther: () => void;
  /** `back`: students that are active again. */
  onAdd: (back: string[]) => void;
  onClose: () => void;
}) {
  const [back, setBack] = useState<string[]>([]);
  const byClass = new Map<string, string[]>();
  for (const s of result.duplicates) byClass.set(s.class, [...(byClass.get(s.class) ?? []), s.name]);
  const count = result.added + back.length;
  const more = result.errors - result.wrong.length;
  return (
    <>
      <PageHead title={name} help={t("students.import_nothing")}>
        <Button kind="secondary" icon="file" disabled={working} onClick={onOther}>
          {t("students.import_other")}
        </Button>
      </PageHead>
      <div className="grid gap-x-5 gap-y-6 md:grid-cols-3">
        <section>
          <Count tone="green" count={result.added} text={t("students.import_new")} />
          <p>
            {Object.entries(result.classes)
              .map(([cls, n]) => t("students.import_class", { class: cls, count: n }))
              .join(", ")}
          </p>
        </section>
        <section>
          <Count tone="grey" count={result.duplicates.length} text={t("students.import_have")} />
          <ul className="max-h-60 space-y-1 overflow-y-auto select-text">
            {[...byClass].map(([cls, names]) => (
              <li key={cls}>
                <strong>{cls}:</strong> {names.join(", ")}
              </li>
            ))}
          </ul>
          {result.duplicates.length > 0 && <p className="mt-1 text-muted">{t("students.import_same")}</p>}
        </section>
        <section>
          <Count tone="red" count={result.errors} text={t("students.import_wrong")} />
          <ul className="max-h-60 space-y-1 overflow-y-auto">
            {result.wrong.map(({ line, why }) => (
              <li key={line}>
                <strong>{t("students.import_line", { line })}</strong> {t(`students.wrong_${why}`)}
              </li>
            ))}
            {more > 0 && <li className="text-muted">{t("students.import_more", { count: more })}</li>}
          </ul>
        </section>
      </div>
      {result.inactive.length > 0 && (
        <section className="mt-7 border-t border-line pt-5">
          <h2 className="text-lg font-extrabold">{t("students.back_title")}</h2>
          <p className="mt-1 mb-3 text-muted">{t("students.import_inactive")}</p>
          <div className="flex flex-wrap gap-x-6 gap-y-2">
            {result.inactive.map((s) => (
              <Check
                key={s.student_id}
                label={`${s.name}, ${s.class}`}
                on={back.includes(s.student_id)}
                onChange={(on) => setBack(on ? [...back, s.student_id] : back.filter((id) => id !== s.student_id))}
              />
            ))}
          </div>
        </section>
      )}
      <div className="mt-7 flex gap-2">
        <Button icon="plus" disabled={working || count === 0} onClick={() => onAdd(back)}>
          {t("students.import_add", { count })}
        </Button>
        <Button kind="secondary" onClick={onClose}>
          {t("common.cancel")}
        </Button>
      </div>
      <FileShape />
    </>
  );
}
