import { Button, Icon, IconButton, SelectField, t, TextField } from "@linor/ui-kit";
import { useEffect, useState, type KeyboardEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ClassGrid, column, CutName, neighbour, useDrag, useSeats } from "./ClassGrid";
import { ConfirmModal } from "./ConfirmModal";
import { Arrow, EntryPage, OtherRoom, TITLE } from "./EntryPage";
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
export function ClassPage({ room, seating, onStart, onLeave }: {
  room: string;
  seating: api.Seating;
  onStart: (cls: string | null) => void;
  onLeave: () => void;
}) {
  /** The question before the start; null is a start without a class. */
  const [asked, setAsked] = useState<string | null>();
  const count = (name: string) => seating.students.filter((s) => s.class === name).length;
  const seated = (name: string) => Object.keys(seating.seats[name] ?? {}).length > 0;
  return (
    <EntryPage scene="class" side={<OtherRoom onClick={onLeave} />}>
      <h1 className={`${TITLE} break-words`}>{room}</h1>
      <p className="mt-2 mb-7.5 max-w-[38em] text-lg text-muted">{t("lesson.class_help")}</p>
      <div role="group" aria-label={t("students.class")} className="grid grid-cols-[repeat(auto-fill,minmax(14.375rem,1fr))] gap-3">
        {classesOf(seating).map((name) => (
          <button
            key={name}
            type="button"
            aria-haspopup="dialog"
            onClick={() => setAsked(name)}
            className="group flex min-h-49 flex-col rounded-md bg-ground p-6 text-left transition-colors hover:bg-link hover:text-white"
          >
            <span className="flex w-full items-center gap-4">
              <strong
                className={`min-w-0 font-tall leading-[0.8] font-black break-words ${name.length < 7 ? "text-[6.5rem]" : "text-[3.25rem]"}`}
              >
                {name}
              </strong>
              <Arrow label={t("room.enter")} />
            </span>
            <span className="mt-5 text-lg font-semibold">{t("lesson.pupils", { count: count(name) })}</span>
            {!seated(name) && (
              <span className="mt-2.5 flex items-center gap-1.75 self-start rounded-lg bg-sun px-2.5 py-1.5 text-[0.9375rem] leading-tight font-bold text-ink">
                <Icon name="warn" className="size-4.5" />
                {t("lesson.no_seats")}
              </span>
            )}
          </button>
        ))}
      </div>
      <button
        type="button"
        aria-haspopup="dialog"
        onClick={() => setAsked(null)}
        className="group -mx-6 mt-11 flex min-h-24 w-[calc(100%+3rem)] items-center gap-8 border-y border-line px-6 py-4.5 text-left transition-colors hover:bg-ground"
      >
        <span>
          <strong className="block text-[1.375rem] leading-tight font-extrabold">{t("lesson.no_class_start")}</strong>
          <span className="mt-0.75 block text-muted">{t("lesson.no_class_help")}</span>
        </span>
        <Arrow label={t("room.enter")} />
      </button>
      {asked !== undefined && (
        <ConfirmModal
          title={asked === null ? t("lesson.no_class_ask") : t("lesson.class_ask", { name: asked })}
          action={t("room.enter")}
          onConfirm={() => onStart(asked)}
          onClose={() => setAsked(undefined)}
        >
          <p>
            {asked !== null && seated(asked)
              ? t("lesson.class_names", { count: count(asked) })
              : `${asked === null ? "" : `${t("lesson.class_no_seats")} `}${t("lesson.numbers_only")}`}
          </p>
        </ConfirmModal>
      )}
    </EntryPage>
  );
}

/** The teacher tells who sits at one computer (7.3.5). */
export function AssignModal({ pc, seating, cls: first, onAssign, onLogout, onClose }: {
  pc: api.PcInfo;
  seating: api.Seating;
  /** The class of the lesson. */
  cls: string | null;
  onAssign: (studentId: string) => void;
  /** Somebody is there. */
  onLogout?: (() => void) | undefined;
  onClose: () => void;
}) {
  const classes = classesOf(seating);
  const [cls, setCls] = useState(classes.find((name) => name === first) ?? classes[0] ?? "");
  const [id, setId] = useState("");
  const [text, setText] = useState("");
  const pcs = useStore((s) => s.snapshot?.pcs) ?? [];
  const wanted = text.trim().toLowerCase();
  const listed = seating.students.filter((s) => s.class === cls && s.name.toLowerCase().includes(wanted));
  /** Where a student is now, or where the seat is. */
  const place = (student: string) => {
    if (pc.student?.id === student) return t("student.here");
    const seat = Object.entries(seating.seats[cls] ?? {}).find(([, who]) => who === student)?.[0];
    const at = pcs.find((x) => x.student?.id === student) ?? pcs.find((x) => x.agent_pk === seat);
    return at ? t("student.at", { name: at.pc_name }) : t("student.no_seat");
  };
  return (
    <ConfirmModal
      title={t("student.who", { name: pc.pc_name })}
      action={t("student.mark")}
      disabled={id === ""}
      onConfirm={() => onAssign(id)}
      onClose={onClose}
    >
      {onLogout && (
        <div className="mb-4 flex items-center justify-between gap-3 border-b border-line pb-4">
          <strong className="min-w-0 break-words">{pc.student?.name}</strong>
          <Button kind="secondary" small onClick={onLogout}>
            {t("student.logout")}
          </Button>
        </div>
      )}
      {classes.length === 0 ? (
        <p className="text-muted">{t("seats.no_students")}</p>
      ) : (
        <div className="flex flex-col gap-3">
          {classes.length > 1 && (
            <SelectField
              label={t("students.class")}
              value={cls}
              onChange={(next) => {
                setCls(next);
                setId("");
              }}
              options={classes.map((name) => ({ value: name, text: name }))}
            />
          )}
          <TextField label={t("student.name")} placeholder={t("student.type_name")} autoFocus value={text} onChange={setText} />
          {listed.length === 0 && <p className="text-muted">{t("history.no_student")}</p>}
          <ul aria-label={`${t("students.class")} ${cls}`} className="max-h-64 overflow-y-auto">
            {listed.map((s) => (
              <li key={s.student_id}>
                <button
                  type="button"
                  aria-pressed={id === s.student_id}
                  onClick={() => setId(s.student_id)}
                  className="flex min-h-11 w-full items-center justify-between gap-3 border-b border-line px-2.5 text-left font-bold hover:bg-sunk aria-pressed:bg-ink aria-pressed:text-white"
                >
                  <span className="min-w-0 break-words">{s.name}</span>
                  <span className="shrink-0 text-sm font-medium opacity-75">{place(s.student_id)}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </ConfirmModal>
  );
}

/** Where the computers stand, and who of the class sits at which (7.2.2). */
export function SeatsPage({ roomId, pcs, cls: now, onAssign }: {
  roomId: string;
  pcs: api.PcInfo[];
  /** The class of the lesson. */
  cls: string | null;
  /** Another student sits there today. */
  onAssign: (pc: api.PcInfo) => void;
}) {
  const { run, notify } = useStore();
  const [seating, setSeating] = useState<api.Seating>();
  const [chosen, setChosen] = useState<string>();
  /** Classes changed here; all of them are saved. */
  const [edited, setEdited] = useState<api.Seats>({});
  const [sorting, setSorting] = useState(false);
  const room = useSeats(pcs);
  useEffect(() => {
    void run(async () => setSeating(await api.seatsGet(roomId)));
  }, [run, roomId]);

  const classes = seating ? classesOf(seating) : [];
  const cls = chosen ?? classes.find((name) => name === now) ?? (seating && lastOf(seating)) ?? classes[0];
  const students = seating?.students.filter((s) => s.class === cls) ?? [];
  const seats = (cls !== undefined && (edited[cls] ?? seating?.seats[cls])) || {};
  const change = (next: Record<string, string>) =>
    cls !== undefined && setEdited({ ...edited, [cls]: next });
  const seatOf = (id: string) => Object.keys(seats).find((pk) => seats[pk] === id);
  /** Whoever sits there already goes to the old place of this one. */
  const seat = (id: string, pk: string | undefined) => {
    const old = seatOf(id);
    if (old === pk) return;
    const next = Object.entries(seats).filter(([key]) => key !== old && key !== pk);
    if (pk !== undefined) {
      const other = seats[pk];
      next.push([pk, id]);
      if (old !== undefined && other !== undefined) next.push([old, other]);
    }
    change(Object.fromEntries(next));
  };
  const drag = useDrag((from, to) => {
    const [kind, id = ""] = split(from);
    const [on, there = ""] = split(to);
    const pk = on === "pc" ? there : on === "student" ? seatOf(there) : undefined;
    if (kind === "student") seat(id, pk);
    else if (pk !== undefined) void room.swap(id, pk);
  });
  const sort = () => {
    setSorting(false);
    change(alphabetical(pcs, students));
  };
  const save = () =>
    run(async () => {
      await api.seatsSet(roomId, edited);
      setSeating(await api.seatsGet(roomId));
      setEdited({});
      notify(t("seats.saved"));
    });
  if (!seating) return null;
  const seated = new Set(Object.values(seats));
  const left = students.filter((s) => !seated.has(s.student_id));
  const [held] = split(drag.holds ?? "");
  const aim = drag.aim;

  const person = (id: string, name: string, onKeyDown: (e: KeyboardEvent) => void, look: string, icon = false) => (
    <button
      type="button"
      {...drag.props(`student:${id}`)}
      onKeyDown={onKeyDown}
      className={`relative max-w-full cursor-grab text-left leading-tight font-bold break-words ${look}`}
    >
      {icon && <Icon name="person" className="size-4.5" />}
      {name}
    </button>
  );
  return (
    <main className="min-h-0 flex-1 overflow-y-auto bg-ground px-7 pt-8 pb-10 max-lg:px-4 max-lg:pt-5">
      <PageHead title={t("seats.title")} help={t(cls === undefined ? "seats.no_students" : "seats.help")}>
        {cls !== undefined && (
          <>
            <SelectField
              className="w-32"
              label={t("students.class")}
              value={cls}
              onChange={setChosen}
              options={classes.map((name) => ({ value: name, text: name }))}
            />
            <Button kind="secondary" icon="list" onClick={() => (seated.size > 0 ? setSorting(true) : sort())}>
              {t("seats.alphabetical")}
            </Button>
            <Button disabled={Object.keys(edited).length === 0} onClick={() => void save()}>
              {t("common.save")}
            </Button>
          </>
        )}
      </PageHead>
      <div className="flex items-start gap-6 max-xl:flex-col max-xl:items-stretch">
        <div className="min-w-0 flex-1 rounded-lg bg-white p-6 max-lg:p-4">
          <ClassGrid label={t("seats.title")}>
            {room.list.map((pc, i) => {
              const pk = pc.agent_pk;
              const id = seats[pk];
              const who = students.find((s) => s.student_id === id);
              const over = aim === `pc:${pk}` || (id !== undefined && aim === `student:${id}`);
              const today = pc.student && pc.student.id !== id ? pc.student.name : undefined;
              return (
                <div
                  key={pk}
                  {...drag.props(`pc:${pk}`)}
                  className={`relative flex min-h-28 min-w-0 cursor-grab flex-col justify-between gap-2 rounded-lg border-[1.5px] px-3 py-2.5 max-lg:px-2 ${column(i)} ${
                    over ? "border-ink bg-sun-soft" : who ? "border-transparent bg-sunk" : "border-dashed border-field bg-white"
                  }`}
                >
                  <span className="flex items-start gap-1">
                    <button
                      type="button"
                      aria-label={t("seats.move_pc", { name: pc.pc_name })}
                      onKeyDown={(e) => room.keyDown(e, pk, false)}
                      className="min-w-0 flex-1 cursor-grab text-left font-tall text-[1.75rem] leading-none font-extrabold max-lg:text-[1.375rem]"
                    >
                      <CutName text={pc.pc_name} />
                    </button>
                    {pc.in_lesson && seating.students.length > 0 && (
                      <IconButton
                        icon="person"
                        label={`${t("student.assign")}: ${pc.pc_name}`}
                        className="-mt-1.5 -mr-2 size-8.5! text-muted hover:text-ink"
                        onClick={() => onAssign(pc)}
                      />
                    )}
                  </span>
                  <span className="min-w-0 text-[0.9375rem] max-lg:text-sm">
                    {who ? (
                      person(
                        who.student_id,
                        who.name,
                        (e) => {
                          const next = neighbour(room.list, pk, e.key);
                          if (!next) return;
                          e.preventDefault();
                          seat(who.student_id, next.agent_pk);
                        },
                        "",
                      )
                    ) : (
                      <span className="text-muted">{t(over && held === "student" ? "seats.here" : "seats.empty")}</span>
                    )}
                    {today !== undefined && <span className="block truncate text-sm text-muted" title={today}>{t("seats.today", { name: today })}</span>}
                  </span>
                </div>
              );
            })}
          </ClassGrid>
        </div>
        {cls !== undefined && (
          <section aria-label={t("seats.left", { count: left.length })} data-drop="left" className="min-h-40 w-65 shrink-0 max-xl:w-full">
            <h2 className="mb-3 text-lg font-extrabold">{t("seats.left", { count: left.length })}</h2>
            <ul className="space-y-2.5 max-xl:grid max-xl:grid-cols-3 max-xl:gap-2.5 max-xl:space-y-0">
              {left.map((s) => (
                <li key={s.student_id}>
                  {person(
                    s.student_id,
                    s.name,
                    (e) => {
                      const free = room.list.find((pc) => seats[pc.agent_pk] === undefined);
                      if (!free || !e.key.startsWith("Arrow")) return;
                      e.preventDefault();
                      seat(s.student_id, free.agent_pk);
                    },
                    "flex min-h-12 w-full items-center gap-2.5 rounded-lg bg-white px-3.5",
                    true,
                  )}
                </li>
              ))}
            </ul>
            <p className="mt-5 text-[0.90625rem] text-muted">{t("seats.keys")}</p>
          </section>
        )}
      </div>
      {sorting && (
        <ConfirmModal
          title={t("seats.alphabetical")}
          action={t("seats.alphabetical")}
          onConfirm={sort}
          onClose={() => setSorting(false)}
        >
          <p>{t("seats.alphabetical_confirm", { class: cls ?? "" })}</p>
        </ConfirmModal>
      )}
    </main>
  );
}

/** `pc:…` or `student:…`: what is moved, and its key. */
const split = (id: string) => id.split(/:(.*)/s);
