import { Button, Icon, Screens, SelectField, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal, UnsavedModal } from "./ConfirmModal";
import { PageHead } from "./PageHead";

/** Students in the order of their names onto the computers in the order of theirs (7.2.2). */
export function alphabetical(
  pcs: Pick<api.PcInfo, "agent_pk" | "pc_name">[],
  students: api.Pupil[],
): Record<string, string> {
  const { compare } = new Intl.Collator("uz", { numeric: true });
  const names = [...students].sort((a, b) => compare(a.name, b.name));
  const places = [...pcs].sort((a, b) => compare(a.pc_name, b.pc_name)).slice(0, names.length);
  return Object.fromEntries(places.map((pc, i) => [pc.agent_pk, names[i]!.student_id]));
}

const classesOf = (seating: api.Seating) => [...new Set(seating.students.map((s) => s.class))];
/** The class of the last lesson, unless it is gone. */
const lastOf = (seating: api.Seating) =>
  classesOf(seating).find((name) => name === seating.last_class);

/** Which class has come: asked only where the students get their places from it (7.2.4). */
export function ClassPage({ room, seating, onStart, onClose }: {
  room: string;
  seating: api.Seating;
  onStart: (cls: string | null) => void;
  onClose: () => void;
}) {
  const [cls, setCls] = useState(lastOf(seating));
  return (
    <main className="flex min-h-0 flex-1 bg-white">
      <div aria-hidden className="w-[27%] shrink-0 overflow-hidden max-lg:w-48">
        <Screens tone="blue" />
      </div>
      <div className="min-w-0 flex-1 overflow-y-auto px-14 py-12 max-lg:px-6">
        <h1 className="text-4xl leading-tight font-extrabold tracking-tight">{t("lesson.which_class", { room })}</h1>
        <p className="mt-2 mb-6 max-w-prose text-muted">{t("lesson.class_help")}</p>
        <div role="group" aria-label={t("students.class")} className="mb-6 flex flex-wrap gap-2">
          {classesOf(seating).map((name) => (
            <button
              key={name}
              type="button"
              aria-pressed={name === cls}
              onClick={() => setCls(name)}
              className="min-w-44 rounded-lg bg-ground p-5 text-left transition-colors hover:bg-sunk aria-pressed:bg-link aria-pressed:text-white"
            >
              <span className="block font-tall text-5xl leading-none font-extrabold">{name}</span>
              <span className="mt-2 block text-sm">
                {t("lesson.pupils", { count: seating.students.filter((s) => s.class === name).length })}
              </span>
            </button>
          ))}
        </div>
        <div className="flex flex-wrap gap-2">
          <Button disabled={cls === undefined} onClick={() => cls !== undefined && onStart(cls)}>
            {t("lesson.start")}
          </Button>
          <Button kind="secondary" onClick={() => onStart(null)}>
            {t("lesson.no_class_start")}
          </Button>
          <Button kind="bare" onClick={onClose}>
            {t("common.cancel")}
          </Button>
        </div>
      </div>
    </main>
  );
}

/** The teacher tells who sits at one computer (7.3.5). */
export function AssignModal({ pc, seating, cls: first, onAssign, onClose }: {
  pc: api.PcInfo;
  seating: api.Seating;
  /** The class of the lesson. */
  cls: string | null;
  onAssign: (studentId: string) => void;
  onClose: () => void;
}) {
  const classes = classesOf(seating);
  const [cls, setCls] = useState(classes.find((name) => name === first) ?? classes[0] ?? "");
  const [id, setId] = useState("");
  return (
    <ConfirmModal
      title={`${t("student.assign")}: ${pc.pc_name}`}
      action={t("student.assign")}
      disabled={id === ""}
      onConfirm={() => onAssign(id)}
      onClose={onClose}
    >
      {classes.length === 0 ? (
        <p className="text-muted">{t("seats.no_students")}</p>
      ) : (
        <div className="flex flex-col gap-3">
          <SelectField
            label={t("students.class")}
            value={cls}
            onChange={(next) => {
              setCls(next);
              setId("");
            }}
            options={classes.map((name) => ({ value: name, text: name }))}
          />
          <SelectField
            label={t("students.name")}
            value={id}
            onChange={setId}
            options={[
              { value: "", text: t("login.choose") },
              ...seating.students
                .filter((s) => s.class === cls)
                .map((s) => ({ value: s.student_id, text: s.name })),
            ]}
          />
        </div>
      )}
    </ConfirmModal>
  );
}

/** Who of the class sits where (7.2.2). */
export function SeatingPage({ roomId, pcs, onClose }: {
  roomId: string;
  pcs: api.PcInfo[];
  onClose: () => void;
}) {
  const run = useStore((s) => s.run);
  const [seating, setSeating] = useState<api.Seating>();
  const [chosen, setChosen] = useState<string>();
  /** Classes changed here; all of them are saved. */
  const [edited, setEdited] = useState<api.Seats>({});
  const [leaving, setLeaving] = useState(false);
  useEffect(() => {
    void run(async () => setSeating(await api.seatsGet(roomId)));
  }, [run, roomId]);
  if (!seating) return null;

  const classes = classesOf(seating);
  const cls = chosen ?? lastOf(seating) ?? classes[0];
  const students = seating.students.filter((s) => s.class === cls);
  const seats = (cls !== undefined && (edited[cls] ?? seating.seats[cls])) || {};
  const change = (next: Record<string, string>) =>
    cls !== undefined && setEdited({ ...edited, [cls]: next });
  // A student has one place, so the old one becomes free.
  const seat = (pk: string, id: string) => {
    const others = Object.entries(seats).filter(([key, value]) => key !== pk && value !== id);
    change(Object.fromEntries(id === "" ? others : [...others, [pk, id]]));
  };
  const save = async () => {
    if (await run(() => api.seatsSet(roomId, edited))) onClose();
  };
  const seated = new Set(Object.values(seats));
  const left = students.filter((s) => !seated.has(s.student_id));
  const changed = Object.keys(edited).length > 0;

  return (
    <main className="min-h-0 flex-1 overflow-y-auto bg-ground px-8 pt-8 pb-10 max-lg:px-4 max-lg:pt-5">
      <PageHead title={t("seats.title")} help={t(cls === undefined ? "seats.no_students" : "seats.help")}>
        {cls !== undefined && (
          <>
            <SelectField
              className="w-36"
              label={t("students.class")}
              value={cls}
              onChange={setChosen}
              options={classes.map((name) => ({ value: name, text: name }))}
            />
            <Button kind="secondary" icon="list" onClick={() => change(alphabetical(pcs, students))}>
              {t("seats.alphabetical")}
            </Button>
            <Button disabled={!changed} onClick={() => void save()}>
              {t("common.save")}
            </Button>
          </>
        )}
        <Button kind="bare" onClick={() => (changed ? setLeaving(true) : onClose())}>
          {t("common.cancel")}
        </Button>
      </PageHead>
      {cls !== undefined && (
        <div className="flex items-start gap-6">
          <div className="grid min-w-0 flex-1 grid-cols-[repeat(auto-fill,minmax(11rem,1fr))] gap-2.5 rounded-lg bg-white p-5">
            {pcs.map((pc) => (
              <label
                key={pc.agent_pk}
                className={`flex min-h-26 flex-col justify-between gap-2 rounded-lg p-3 ${seats[pc.agent_pk] === undefined ? "border-[1.5px] border-dashed border-field" : "bg-sunk"}`}
              >
                <span className="font-tall text-3xl leading-none font-extrabold">{pc.pc_name}</span>
                <select
                  value={seats[pc.agent_pk] ?? ""}
                  onChange={(e) => seat(pc.agent_pk, e.target.value)}
                  className="h-10 w-full rounded-md border-[1.5px] border-field bg-white px-2 font-semibold"
                >
                  <option value="">{t("seats.empty")}</option>
                  {students.map((s) => (
                    <option key={s.student_id} value={s.student_id}>
                      {s.name}
                    </option>
                  ))}
                </select>
              </label>
            ))}
          </div>
          {left.length > 0 && (
            <section className="w-56 shrink-0 max-lg:w-44">
              <h2 className="mb-3 text-lg font-extrabold">{t("seats.left", { count: left.length })}</h2>
              <ul className="space-y-1.5">
                {left.map((s) => (
                  <li key={s.student_id} className="flex min-h-11 items-center gap-2.5 rounded-lg bg-white px-3 font-semibold">
                    <Icon name="person" />
                    {s.name}
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
      )}
      {leaving && <UnsavedModal onLeave={onClose} onClose={() => setLeaving(false)} />}
    </main>
  );
}
