import { Button, errorText, IconButton, Modal, Note, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { ConfirmModal } from "../components/ConfirmModal";
import { NameModal } from "../components/NameModal";
import { PageHead } from "../components/PageHead";
import { TD as CELL, TH as HEAD } from "../components/table";
import { useStore } from "../store";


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
function Roster() {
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
    <div className="mb-7 space-y-3">
      <Note
        role="note"
        tone={info.unpublished || info.stale ? "yellow" : "grey"}
        icon={info.unpublished || info.stale ? "warn" : "send"}
        action={
          <Button small kind={info.stale || info.unpublished ? "primary" : "secondary"} onClick={() => void publish()}>
            {t(info.stale ? "roster.publish_again" : "roster.publish")}
          </Button>
        }
      >
        {info.unpublished && <p>{t("roster.unpublished")}</p>}
        <p className={info.unpublished ? "font-normal" : ""}>
          {info.serial === 0
            ? t("roster.none")
            : t("roster.state", { serial: info.serial, count: info.synced, total: info.total })}
        </p>
        {info.stale && <p>{t("roster.stale")}</p>}
      </Note>
      {info.refused.length > 0 && (
        <ul className="text-danger">
          {info.refused.map((r) => (
            <li key={r.pc_name}>{`${r.pc_name}: ${errorText(r.code)}`}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

const importText = (key: "students.imported" | "students.import_plan", result: api.ImportResult) =>
  t(key, {
    added: result.added,
    duplicates: result.duplicates.length + result.inactive.length,
    errors: result.errors,
  });

/** What the file would change; nothing is written before the answer. */
function ImportModal({ result, onAdd, onActivate, onClose }: {
  result: api.ImportResult;
  onAdd: () => void;
  onActivate: () => void;
  onClose: () => void;
}) {
  const list = (note: string, names: string[]) =>
    names.length > 0 && (
      <>
        <p className="mt-3">{note}</p>
        <ul className="mt-1 max-h-48 list-disc overflow-y-auto pl-5 text-muted select-text">
          {names.map((name, i) => (
            <li key={i}>{name}</li>
          ))}
        </ul>
      </>
    );
  return (
    <Modal
      title={t("students.import")}
      onClose={onClose}
      footer={
        <>
          {result.added > 0 && <Button onClick={onAdd}>{t("students.import_add", { count: result.added })}</Button>}
          {result.inactive.length > 0 && (
            <Button kind="secondary" onClick={onActivate}>
              {t("students.activate", { count: result.inactive.length })}
            </Button>
          )}
          <Button kind={result.added > 0 ? "secondary" : "primary"} onClick={onClose}>
            {t(result.added > 0 ? "common.cancel" : "common.close")}
          </Button>
        </>
      }
    >
      <p>{importText("students.import_plan", result)}</p>
      {result.error_lines.length > 0 && (
        <p className="mt-3">{t("students.import_lines", { list: result.error_lines.join(", ") })}</p>
      )}
      {list(t("students.import_inactive"), result.inactive.map((s) => s.name))}
      {list(t("students.import_same"), result.duplicates)}
    </Modal>
  );
}

/** Classes and students of the organization (7.1.2). */
export function StudentsTab() {
  const { run, notify } = useStore();
  const [students, setStudents] = useState<api.StudentInfo[]>();
  const [cls, setCls] = useState<string>();
  const [edit, setEdit] = useState<Edit>();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [dialog, setDialog] = useState<
    { kind: "pins" } | { kind: "move" } | { kind: "delete"; student: api.StudentInfo } | { kind: "import"; path: string; result: api.ImportResult }
  >();
  const [working, setWorking] = useState(false);

  const load = useCallback(() => run(async () => setStudents(await api.studentsList())), [run]);
  useEffect(() => void load(), [load]);
  if (!students) return null;

  const classes = [...new Set(students.map((s) => s.class))];
  const shown = students.filter((s) => cls === undefined || s.class === cls);
  const act = async (action: () => Promise<unknown>) => {
    setDialog(undefined);
    setWorking(true);
    await run(async () => void (await action()));
    await load();
    setWorking(false);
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
      useStore.setState({ pins: await api.studentsMakePins(picked.map((s) => s.student_id)) });
      setChosen(new Set());
    });
  const setActive = (ids: string[], active: boolean) =>
    act(async () => {
      for (const id of ids) await api.studentSetActive(id, active);
      setChosen(new Set());
    });
  const importCsv = () =>
    act(async () => {
      const path = await api.chooseCsv();
      if (path === null) return;
      setDialog({ kind: "import", path, result: await api.studentsImport(path, false) });
    });
  const addFrom = (path: string) =>
    act(async () => notify(importText("students.imported", await api.studentsImport(path, true))));

  return (
    <>
      <PageHead title={t("admin.tab_students")} help={t("students.import_hint")}>
        <Button kind="secondary" icon="file" disabled={working} onClick={() => void importCsv()}>
          {t("students.import")}
        </Button>
        <Button icon="plus" onClick={() => setEdit({ cls: cls ?? "" })}>
          {t("students.add")}
        </Button>
      </PageHead>
      <Roster />
      <div className="flex items-start gap-8 max-lg:gap-5">
        <section aria-label={t("students.classes")} className="w-40 shrink-0 max-lg:w-28">
          <ul>
            {[undefined, ...classes].map((name) => (
              <li key={name ?? ""} className="border-b border-line">
                <button
                  type="button"
                  aria-pressed={cls === name}
                  onClick={() => setCls(name)}
                  className="flex min-h-11 w-full items-center justify-between px-3 text-left font-bold hover:bg-ground aria-pressed:bg-accent aria-pressed:text-white"
                >
                  {name ?? t("students.all")}
                  <span aria-hidden className="font-normal tabular-nums opacity-70">
                    {students.filter((s) => name === undefined || s.class === name).length}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
        <div className="min-w-0 flex-1">
          <div className="mb-4 flex flex-wrap items-center gap-2">
            <Button
              kind="secondary"
              small
              icon="key"
              disabled={working || picked.length === 0}
              onClick={() => (picked.some((s) => s.has_pin) ? setDialog({ kind: "pins" }) : void makePins())}
            >
              {working ? t("common.wait") : t("students.make_pins", { count: picked.length })}
            </Button>
            <Button
              kind="secondary"
              small
              disabled={working || !picked.some((s) => s.active)}
              onClick={() => void setActive(picked.filter((s) => s.active).map((s) => s.student_id), false)}
            >
              {t("students.deactivate", { count: picked.filter((s) => s.active).length })}
            </Button>
            {cls !== undefined && (
              <Button kind="secondary" small disabled={working} onClick={() => setDialog({ kind: "move" })}>
                {t("students.move")}
              </Button>
            )}
            <span className="ml-auto text-muted tabular-nums">
              {t("students.count", { count: shown.length })}
            </span>
          </div>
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
              <tbody>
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
                    <td className={`${CELL} font-bold`}>{s.name}</td>
                    <td className={CELL}>{s.class}</td>
                    <td className={CELL}>{t(s.has_pin ? "students.pin_yes" : "students.pin_no")}</td>
                    <td className={CELL}>
                      <Check
                        label={t("students.active")}
                        on={s.active}
                        onChange={(on) => void setActive([s.student_id], on)}
                      />
                    </td>
                    <td className={`${CELL} text-right`}>
                      {!s.active && (
                        <IconButton
                          icon="trash"
                          label={t("students.delete")}
                          className="text-danger"
                          onClick={() => setDialog({ kind: "delete", student: s })}
                        />
                      )}
                      <IconButton
                        icon="edit"
                        label={t("students.edit")}
                        onClick={() => setEdit({ student: s, cls: s.class })}
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
        {dialog?.kind === "pins" && (
          <ConfirmModal
            title={t("students.make_pins", { count: picked.length })}
            action={t("students.pins_replace")}
            danger
            onConfirm={() => void makePins()}
            onClose={() => setDialog(undefined)}
          >
            <p>{t("students.pins_old", { count: picked.filter((s) => s.has_pin).length })}</p>
          </ConfirmModal>
        )}
        {dialog?.kind === "move" && cls !== undefined && (
          <NameModal
            title={t("students.move")}
            label={t("students.move_to", { class: cls })}
            initial={cls}
            max={20}
            onSave={(to) =>
              void act(async () => {
                await api.classMove(cls, to);
                setCls(to);
              })
            }
            onClose={() => setDialog(undefined)}
          />
        )}
        {dialog?.kind === "delete" && (
          <ConfirmModal
            title={t("students.delete")}
            action={t("students.delete")}
            danger
            onConfirm={() => void act(() => api.studentDelete(dialog.student.student_id))}
            onClose={() => setDialog(undefined)}
          >
            <p>{t("students.delete_confirm", { name: dialog.student.name })}</p>
          </ConfirmModal>
        )}
        {dialog?.kind === "import" && (
          <ImportModal
            result={dialog.result}
            onAdd={() => void addFrom(dialog.path)}
            onActivate={() => void setActive(dialog.result.inactive.map((s) => s.student_id), true)}
            onClose={() => setDialog(undefined)}
          />
        )}
        {edit && <StudentModal edit={edit} onSave={save} onClose={() => setEdit(undefined)} />}
      </div>
    </>
  );
}
