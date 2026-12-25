import { Button, SelectField, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal, UnsavedModal } from "./ConfirmModal";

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

/** The class is not needed for a lesson (7.2.4). */
export function StartModal({ seating, onStart, onClose }: {
  seating: api.Seating;
  onStart: (cls: string | null) => void;
  onClose: () => void;
}) {
  const [cls, setCls] = useState(lastOf(seating) ?? "");
  return (
    <ConfirmModal
      title={t("lesson.start")}
      action={t("lesson.start")}
      onConfirm={() => onStart(cls || null)}
      onClose={onClose}
    >
      <SelectField
        label={t("students.class")}
        value={cls}
        onChange={setCls}
        options={[
          { value: "", text: t("lesson.no_class") },
          ...classesOf(seating).map((name) => ({ value: name, text: name })),
        ]}
      />
    </ConfirmModal>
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
export function SeatingModal({ roomId, pcs, onClose }: {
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
  const left = students.length - Object.keys(seats).length;
  const changed = Object.keys(edited).length > 0;

  if (leaving) return <UnsavedModal onLeave={onClose} onClose={() => setLeaving(false)} />;
  return (
    <ConfirmModal
      title={t("seats.title")}
      action={t("common.save")}
      disabled={!changed}
      onConfirm={() => void save()}
      onClose={() => (changed ? setLeaving(true) : onClose())}
    >
      {cls === undefined ? (
        <p className="text-muted">{t("seats.no_students")}</p>
      ) : (
        <>
          <div className="mb-3 flex items-end gap-3">
            <div className="w-40">
              <SelectField
                label={t("students.class")}
                value={cls}
                onChange={setChosen}
                options={classes.map((name) => ({ value: name, text: name }))}
              />
            </div>
            <Button kind="secondary" onClick={() => change(alphabetical(pcs, students))}>
              {t("seats.alphabetical")}
            </Button>
          </div>
          <div className="grid grid-cols-2 gap-3">
            {pcs.map((pc) => (
              <SelectField
                key={pc.agent_pk}
                label={pc.pc_name}
                value={seats[pc.agent_pk] ?? ""}
                onChange={(id) => seat(pc.agent_pk, id)}
                options={[
                  { value: "", text: t("seats.empty") },
                  ...students.map((s) => ({ value: s.student_id, text: s.name })),
                ]}
              />
            ))}
          </div>
          {left > 0 && <p className="mt-3 text-muted">{t("seats.left", { count: left })}</p>}
        </>
      )}
    </ConfirmModal>
  );
}
