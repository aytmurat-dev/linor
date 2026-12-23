import { Button, Card, errorText, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { ConfirmModal } from "../components/ConfirmModal";
import { PinsModal } from "../components/PinsModal";
import { useStore } from "../store";

const HEAD = "py-1.5 pr-3 text-left text-xs font-normal text-muted";
const CELL = "py-1.5 pr-3 align-middle";

type Edit = { student?: api.StudentInfo; cls: string };

function StudentModal({ edit, onSave, onClose }: {
  edit: Edit;
  onSave: (name: string, cls: string) => void;
  onClose: () => void;
}) {
  const [name, setName] = useState(edit.student?.name ?? "");
  const [cls, setCls] = useState(edit.student?.class ?? edit.cls);
  const ready = name.trim() !== "" && cls.trim() !== "";
  const save = () => ready && onSave(name.trim(), cls.trim());
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    save();
  };
  return (
    <ConfirmModal
      title={t(edit.student ? "students.edit" : "students.add")}
      action={t("common.save")}
      disabled={!ready}
      onConfirm={save}
      onClose={onClose}
    >
      <form onSubmit={submit} className="flex flex-col gap-3">
        <TextField label={t("students.name")} value={name} onChange={setName} maxLength={80} autoFocus />
        <TextField label={t("students.class")} value={cls} onChange={setCls} maxLength={20} placeholder="5-A" />
        <button type="submit" hidden />
      </form>
    </ConfirmModal>
  );
}

const ROSTER_EVERY_MS = 5000;

/** The signed roster and its way to the computers (7.1.5, 7.1.6). */
function RosterCard() {
  const { run, notify } = useStore();
  const [info, setInfo] = useState<api.RosterInfo>();
  const load = useCallback(() => run(async () => setInfo(await api.rosterInfo())), [run]);
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), ROSTER_EVERY_MS);
    return () => clearInterval(timer);
  }, [load]);
  if (!info) return null;
  const publish = async () => {
    await run(async () => {
      const serial = await api.rosterPublish();
      notify(t("roster.published", { serial }));
    });
    await load();
  };
  return (
    <Card className="mb-4">
      <div className="flex flex-wrap items-center gap-3">
        <p className="mr-auto">
          {info.serial === 0
            ? t("roster.none")
            : t("roster.state", { serial: info.serial, count: info.synced, total: info.total })}
        </p>
        {info.unpublished && (
          <span className="rounded-full bg-warn/10 px-2.5 py-0.5 text-warn">{t("roster.unpublished")}</span>
        )}
        <Button kind={info.stale || info.unpublished ? "primary" : "secondary"} onClick={() => void publish()}>
          {t(info.stale ? "roster.publish_again" : "roster.publish")}
        </Button>
      </div>
      {info.stale && (
        <p role="note" className="mt-3 rounded-md bg-warn/10 p-3 text-warn">
          {t("roster.stale")}
        </p>
      )}
      {info.refused.length > 0 && (
        <ul className="mt-3 text-danger">
          {info.refused.map((r) => (
            <li key={r.pc_name}>{`${r.pc_name}: ${errorText(r.code)}`}</li>
          ))}
        </ul>
      )}
    </Card>
  );
}

/** Classes and students of the organization (7.1.2). */
export function StudentsTab() {
  const { run, notify } = useStore();
  const [students, setStudents] = useState<api.StudentInfo[]>();
  const [cls, setCls] = useState<string>();
  const [edit, setEdit] = useState<Edit>();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [cards, setCards] = useState<api.PinCard[]>();

  const load = useCallback(() => run(async () => setStudents(await api.studentsList())), [run]);
  useEffect(() => void load(), [load]);
  if (!students) return null;

  const classes = [...new Set(students.map((s) => s.class))];
  const shown = students.filter((s) => cls === undefined || s.class === cls);
  const act = async (action: () => Promise<unknown>) => {
    await run(async () => void (await action()));
    await load();
  };
  const save = (name: string, value: string) => {
    const student = edit?.student;
    setEdit(undefined);
    void act(() =>
      student ? api.studentEdit(student.student_id, name, value) : api.studentAdd(name, value),
    );
  };

  const picked = shown.filter((s) => chosen.has(s.student_id));
  const choose = (ids: string[], on: boolean) =>
    setChosen((old) => {
      const next = new Set(old);
      for (const id of ids) {
        if (on) next.add(id);
        else next.delete(id);
      }
      return next;
    });
  const makePins = () =>
    act(async () => {
      setCards(await api.studentsMakePins(picked.map((s) => s.student_id)));
      setChosen(new Set());
    });
  const importCsv = () =>
    act(async () => {
      const path = await api.chooseCsv();
      if (path === null) return;
      const result = await api.studentsImport(path);
      notify(t("students.imported", { ...result }));
    });

  return (
    <>
      <RosterCard />
      <div className="flex items-start gap-4">
        <Card className="w-48 shrink-0">
          <h2 className="mb-2 font-semibold">{t("students.classes")}</h2>
          <ul className="flex flex-col gap-0.5">
            {[undefined, ...classes].map((name) => (
              <li key={name ?? ""}>
                <button
                  type="button"
                  aria-pressed={cls === name}
                  onClick={() => setCls(name)}
                  className="w-full rounded-md px-2 py-1 text-left hover:bg-line/50 aria-pressed:bg-accent/10 aria-pressed:font-medium"
                >
                  {name ?? t("students.all")}
                </button>
              </li>
            ))}
          </ul>
        </Card>
        <Card className="min-w-0 flex-1">
          <div className="mb-3 flex items-center gap-2">
            <Button onClick={() => setEdit({ cls: cls ?? "" })}>{t("students.add")}</Button>
            <Button kind="secondary" onClick={() => void importCsv()}>
              {t("students.import")}
            </Button>
            <Button kind="secondary" disabled={picked.length === 0} onClick={() => void makePins()}>
              {t("students.make_pins", { count: picked.length })}
            </Button>
            <span className="ml-auto text-muted tabular-nums">
              {t("students.count", { count: shown.length })}
            </span>
          </div>
          <p className="mb-3 text-xs text-muted">{t("students.import_hint")}</p>
          {shown.length === 0 ? (
            <p className="text-muted">{t("students.none")}</p>
          ) : (
            <table className="w-full">
              <thead>
                <tr>
                  <th className={HEAD}>
                    <input
                      type="checkbox"
                      aria-label={t("students.choose_all")}
                      checked={picked.length === shown.length}
                      onChange={(e) => choose(shown.map((s) => s.student_id), e.target.checked)}
                    />
                  </th>
                  <th className={HEAD}>{t("students.name")}</th>
                  <th className={HEAD}>{t("students.class")}</th>
                  <th className={HEAD}>{t("students.pin")}</th>
                  <th className={HEAD}>{t("students.active")}</th>
                  <th className={HEAD} />
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {shown.map((s) => (
                  <tr key={s.student_id} className={s.active ? "" : "text-muted"}>
                    <td className={CELL}>
                      <input
                        type="checkbox"
                        aria-label={t("students.choose", { name: s.name })}
                        checked={chosen.has(s.student_id)}
                        onChange={(e) => choose([s.student_id], e.target.checked)}
                      />
                    </td>
                    <td className={CELL}>{s.name}</td>
                    <td className={CELL}>{s.class}</td>
                    <td className={CELL}>{t(s.has_pin ? "students.pin_yes" : "students.pin_no")}</td>
                    <td className={CELL}>
                      <Check
                        label={t("students.active")}
                        on={s.active}
                        onChange={(on) => void act(() => api.studentSetActive(s.student_id, on))}
                      />
                    </td>
                    <td className={`${CELL} text-right`}>
                      <Button kind="secondary" onClick={() => setEdit({ student: s, cls: s.class })}>
                        {t("students.edit")}
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </Card>
        {cards && <PinsModal cards={cards} onClose={() => setCards(undefined)} />}
        {edit && <StudentModal edit={edit} onSave={save} onClose={() => setEdit(undefined)} />}
      </div>
    </>
  );
}
