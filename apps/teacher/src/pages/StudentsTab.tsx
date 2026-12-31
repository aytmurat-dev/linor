import { Button, errorText, IconButton, Note, SelectField, t, Tag, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { ConfirmModal } from "../components/ConfirmModal";
import { Empty, PageHead } from "../components/PageHead";
import { TD as CELL, TH as HEAD } from "../components/table";
import { useStore } from "../store";
import { FileShape, ImportPage } from "./ImportPage";

type Edit = { student?: api.StudentInfo; cls: string };

/** The choice that lets a class be written. */
const NEW_CLASS = "";

function StudentModal({ edit, classes, onSave, onClose }: {
  edit: Edit;
  classes: string[];
  onSave: (name: string, cls: string, active: boolean) => void;
  onClose: () => void;
}) {
  const { student } = edit;
  const [name, setName] = useState(student?.name ?? "");
  const [cls, setCls] = useState(student?.class ?? (edit.cls || classes[0]) ?? NEW_CLASS);
  const [other, setOther] = useState("");
  const [active, setActive] = useState(student?.active ?? true);
  const value = (cls === NEW_CLASS ? other : cls).trim();
  const ready = name.trim() !== "" && value !== "";
  const save = () => ready && onSave(name.trim(), value, active);
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    save();
  };
  return (
    <ConfirmModal
      title={student?.name ?? t("students.add")}
      action={t(student ? "common.save" : "students.add_one")}
      disabled={!ready}
      onConfirm={save}
      onClose={onClose}
    >
      <form onSubmit={submit} className="flex flex-col gap-3">
        <TextField label={t("students.name")} value={name} onChange={setName} maxLength={80} autoFocus />
        <SelectField
          label={t("students.class")}
          value={cls}
          onChange={setCls}
          options={[...classes.map((c) => ({ value: c, text: c })), { value: NEW_CLASS, text: t("students.new_class") }]}
        />
        {cls === NEW_CLASS && (
          <TextField label={t("students.new_class")} value={other} onChange={setOther} maxLength={20} placeholder="5-A" />
        )}
        {student ? (
          <div>
            <Check label={t("students.active")} on={active} onChange={setActive} />
            <p className="mt-1 ml-7 text-sm text-muted">{t("students.off_note")}</p>
          </div>
        ) : (
          <p className="text-muted">{t("students.publish_later")}</p>
        )}
        <button type="submit" hidden />
      </form>
    </ConfirmModal>
  );
}

function MoveModal({ cls, count, taken, onSave, onClose }: {
  cls: string;
  count: number;
  /** Classes with active students. */
  taken: string[];
  onSave: (to: string) => void;
  onClose: () => void;
}) {
  const [to, setTo] = useState(cls);
  const name = to.trim();
  const full = name !== cls && taken.includes(name);
  const ready = name !== "" && name !== cls && !full;
  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    if (ready) onSave(name);
  };
  return (
    <ConfirmModal
      title={t("students.move_title", { class: cls })}
      action={t("students.move_do")}
      disabled={!ready}
      onConfirm={() => onSave(name)}
      onClose={onClose}
    >
      <form onSubmit={submit}>
        <TextField
          label={t("students.move_to")}
          value={to}
          onChange={setTo}
          maxLength={20}
          error={full ? t("students.move_full", { class: name }) : undefined}
          autoFocus
        />
      </form>
      <p className="mt-3 text-muted">{t("students.move_note", { count })}</p>
    </ConfirmModal>
  );
}

const ROSTER_EVERY_MS = 5000;

/** The signed roster and its way to the computers (7.1.5, 7.1.6). */
function useRoster() {
  const { run, notify } = useStore();
  const [info, setInfo] = useState<api.RosterInfo>();
  const load = useCallback(() => run(async () => setInfo(await api.rosterInfo())), [run]);
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), ROSTER_EVERY_MS);
    return () => clearInterval(timer);
  }, [load]);
  const publish = async () => {
    await run(async () => {
      const serial = await api.rosterPublish();
      notify(t("roster.published", { serial }));
    });
    await load();
  };
  return { info: info ?? undefined, load, publish };
}

function RosterState({ info }: { info: api.RosterInfo }) {
  const news = info.stale
    ? t("roster.stale")
    : info.unpublished
      ? info.added > 0
        ? t("roster.added", { count: info.added })
        : t("roster.unpublished")
      : undefined;
  return (
    <div className="mb-6 space-y-2">
      {news !== undefined && <Note role="note">{news}</Note>}
      {info.serial > 0 && (
        <p className="text-muted">{t("roster.state", { serial: info.serial, count: info.synced, total: info.total })}</p>
      )}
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

/** Classes and students of the organization (7.1.2). */
export function StudentsTab() {
  const { run, notify } = useStore();
  const roster = useRoster();
  const [students, setStudents] = useState<api.StudentInfo[]>();
  const [cls, setCls] = useState<string>();
  const [edit, setEdit] = useState<Edit>();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [dialog, setDialog] = useState<"pins" | "move" | "off" | "delete">();
  const [file, setFile] = useState<{ path: string; result: api.ImportResult }>();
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
    await Promise.all([load(), roster.load()]);
    setWorking(false);
  };
  const save = (name: string, value: string, active: boolean) => {
    const student = edit?.student;
    setEdit(undefined);
    void act(async () => {
      if (!student) return void (await api.studentAdd(name, value));
      if (name !== student.name || value !== student.class) await api.studentEdit(student.student_id, name, value);
      if (active !== student.active) await api.studentSetActive(student.student_id, active);
    });
  };

  const picked = shown.filter((s) => chosen.has(s.student_id));
  const ids = picked.map((s) => s.student_id);
  const choose = (which: string[], on: boolean) =>
    setChosen((old) => {
      const next = new Set(old);
      for (const id of which) {
        if (on) next.add(id);
        else next.delete(id);
      }
      return next;
    });
  const makePins = () =>
    act(async () => {
      useStore.setState({ pins: await api.studentsMakePins(ids) });
      setChosen(new Set());
    });
  const each = (what: (id: string) => Promise<unknown>) =>
    act(async () => {
      for (const id of ids) await what(id);
      setChosen(new Set());
    });
  const allOff = picked.length > 0 && picked.every((s) => !s.active);
  const importCsv = () =>
    act(async () => {
      const path = await api.chooseCsv();
      if (path !== null) setFile({ path, result: await api.studentsImport(path, false) });
    });
  const addFrom = (path: string, back: string[]) =>
    act(async () => {
      const { added } = await api.studentsImport(path, true);
      for (const id of back) await api.studentSetActive(id, true);
      setFile(undefined);
      notify(t("students.imported", { count: added + back.length }));
    });

  if (file)
    return (
      <ImportPage
        key={file.path}
        name={file.path.split(/[\\/]/).pop() ?? file.path}
        result={file.result}
        working={working}
        onOther={() => void importCsv()}
        onAdd={(back) => void addFrom(file.path, back)}
        onClose={() => setFile(undefined)}
      />
    );

  const modal = edit && <StudentModal edit={edit} classes={classes} onSave={save} onClose={() => setEdit(undefined)} />;
  if (students.length === 0)
    return (
      <>
        <PageHead title={t("admin.tab_students")} />
        <Empty icon="person" title={t("students.empty_title")} text={t("students.empty_text")}>
          <Button icon="file" disabled={working} onClick={() => void importCsv()}>
            {t("students.import")}
          </Button>
          <Button kind="secondary" icon="plus" onClick={() => setEdit({ cls: "" })}>
            {t("students.add_single")}
          </Button>
        </Empty>
        <FileShape />
        {modal}
      </>
    );

  const only = picked.length === 1 ? picked[0] : undefined;
  return (
    <>
      <PageHead title={t("admin.tab_students")}>
        <div className="flex flex-wrap gap-2">
          <Button kind="secondary" icon="file" disabled={working} onClick={() => void importCsv()}>
            {t("students.import")}
          </Button>
          <Button kind="secondary" icon="plus" onClick={() => setEdit({ cls: cls ?? "" })}>
            {t("students.add")}
          </Button>
          <Button icon="send" onClick={() => void roster.publish()}>
            {t("roster.publish")}
          </Button>
        </div>
      </PageHead>
      {roster.info && <RosterState info={roster.info} />}
      <div className="flex items-start gap-9 max-lg:gap-5">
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
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <strong className="mr-2 tabular-nums">{t("students.chosen", { count: picked.length })}</strong>
            <Button
              kind="secondary"
              small
              icon="key"
              disabled={working || picked.length === 0}
              onClick={() => (picked.some((s) => s.has_pin) ? setDialog("pins") : void makePins())}
            >
              {working ? t("common.wait") : t("students.make_pins")}
            </Button>
            {cls !== undefined && (
              <Button kind="secondary" small disabled={working} onClick={() => setDialog("move")}>
                {t("students.move")}
              </Button>
            )}
            <Button
              kind="secondary"
              small
              disabled={working || picked.length === 0}
              onClick={() => (allOff ? void each((id) => api.studentSetActive(id, true)) : setDialog("off"))}
            >
              {t(allOff ? "students.activate" : "students.deactivate")}
            </Button>
            <Button
              kind="bare"
              small
              icon="trash"
              className="text-danger!"
              disabled={working || picked.length === 0}
              onClick={() => setDialog("delete")}
            >
              {t("students.delete")}
            </Button>
          </div>
          <table className="w-full">
            <thead>
              <tr>
                <th className={`${HEAD} w-12 pl-2`}>
                  <input
                    type="checkbox"
                    aria-label={t("students.choose_all")}
                    checked={picked.length === shown.length && shown.length > 0}
                    onChange={(e) => choose(shown.map((s) => s.student_id), e.target.checked)}
                  />
                </th>
                <th className={HEAD}>{t("students.name")}</th>
                <th className={HEAD}>{t("students.class")}</th>
                <th className={HEAD}>{t("students.pin")}</th>
                <th className={HEAD}>{t("pcs.state")}</th>
                <th className={HEAD} />
              </tr>
            </thead>
            <tbody>
              {shown.map((s) => (
                <tr key={s.student_id}>
                  <td className={`${CELL} pl-2`}>
                    <input
                      type="checkbox"
                      aria-label={t("students.choose", { name: s.name })}
                      checked={chosen.has(s.student_id)}
                      onChange={(e) => choose([s.student_id], e.target.checked)}
                    />
                  </td>
                  <td className={`${CELL} font-semibold`}>{s.name}</td>
                  <td className={CELL}>{s.class}</td>
                  <td className={`${CELL} ${s.has_pin ? "" : "text-muted"}`}>
                    {t(s.has_pin ? "students.pin_yes" : "students.pin_no")}
                  </td>
                  <td className={CELL}>
                    <Tag tone={s.active ? "green" : "grey"}>{t(s.active ? "students.active" : "students.inactive")}</Tag>
                  </td>
                  <td className={`${CELL} text-right`}>
                    <IconButton
                      icon="edit"
                      label={t("students.edit", { name: s.name })}
                      onClick={() => setEdit({ student: s, cls: s.class })}
                    />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        {dialog === "pins" && (
          <ConfirmModal
            title={t("students.pins_ask", { count: picked.length })}
            action={t("students.make_pins")}
            onConfirm={() => void makePins()}
            onClose={() => setDialog(undefined)}
          >
            <p>{t("students.pins_old", { count: picked.filter((s) => s.has_pin).length })}</p>
          </ConfirmModal>
        )}
        {dialog === "move" && cls !== undefined && (
          <MoveModal
            cls={cls}
            count={shown.length}
            taken={students.filter((s) => s.active).map((s) => s.class)}
            onSave={(to) =>
              void act(async () => {
                await api.classMove(cls, to);
                setCls(to);
              })
            }
            onClose={() => setDialog(undefined)}
          />
        )}
        {dialog === "off" && (
          <ConfirmModal
            title={t("students.off_ask", { count: picked.length })}
            action={t("students.deactivate")}
            onConfirm={() => void each((id) => api.studentSetActive(id, false))}
            onClose={() => setDialog(undefined)}
          >
            <p>{t("students.off_text")}</p>
          </ConfirmModal>
        )}
        {dialog === "delete" && (
          <ConfirmModal
            title={only ? t("students.delete_ask", { name: only.name }) : t("students.delete_many", { count: picked.length })}
            action={t("students.delete")}
            danger
            onConfirm={() => void each(api.studentDelete)}
            onClose={() => setDialog(undefined)}
          >
            <p>{t("students.delete_confirm")}</p>
            <p className="mt-2 font-bold">{t("org_key.no_way_back")}</p>
          </ConfirmModal>
        )}
        {modal}
      </div>
    </>
  );
}
