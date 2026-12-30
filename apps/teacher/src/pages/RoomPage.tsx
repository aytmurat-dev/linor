import { Button, Note, t } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { AppsPanel } from "../components/AppsPanel";
import { ConfirmModal } from "../components/ConfirmModal";
import { ExamModal, ExamResults } from "../components/ExamModals";
import { FilesPanel } from "../components/FilesPanel";
import { InternetPanel } from "../components/InternetPanel";
import { QuizModal, QuizProgress, QuizResults } from "../components/QuizModals";
import { RestorePage } from "../components/RestorePage";
import { RoomPicture } from "../components/RoomPicture";
import { RoomScreens } from "../components/RoomScreens";
import { AssignModal, ClassPage, SeatsPage } from "../components/SeatingModal";
import { reportResults, resume, useStore, type Page } from "../store";

type Dialog =
  | { kind: "start"; seating: api.Seating; busy: api.Busy }
  | { kind: "force" | "skip" }
  | { kind: "assign"; pc: api.PcInfo; seating: api.Seating };
/** Forms that stay when another section opens: nothing that was typed is lost. */
type Kept = Extract<Page, "seats" | "files" | "quiz" | "exam">;
const KEPT: Page[] = ["seats", "files", "quiz", "exam"] satisfies Kept[];

/** The computers connect one after another: a busy one must be seen before the room is taken. */
const SETTLE_MS = 1_000;

export function RoomPage({ roomId }: { roomId: string }) {
  const { rooms, snapshot, page, openPage, run, notify, leaveRoom, dropLesson } = useStore();
  const admin = useStore((s) => s.status !== null && s.status.access !== "none");
  const [dialog, setDialog] = useState<Dialog>();
  const [launchers, setLaunchers] = useState<api.LauncherInfo[]>();
  const [working, setWorking] = useState(false);

  const room = rooms.find((r) => r.room_id === roomId);
  const current = snapshot?.room_id === roomId ? snapshot : null;
  const pcs = current?.pcs ?? [];
  const lesson = current?.lesson ?? null;
  const mine = lesson?.mine === true;
  const quiz = current?.quiz ?? null;
  const exam = current?.exam ?? null;
  const busyRoom = lesson !== null && !mine;
  const busyPcs = pcs.filter((pc) => pc.busy_owner !== null);
  const freePcs = busyRoom ? pcs.filter((pc) => pc.connected && pc.busy_owner === null).length : 0;
  const someFree = freePcs > 0;
  const noRelay = current?.relay === false && pcs.length > 0 && !pcs.some((pc) => pc.online);

  const nameOf = (pk: string) => pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk;

  /** What waits for its answer: a second click must not send it again. */
  const sending = useRef<Dialog>(undefined);
  // What is open stays until the action has worked, so a refusal does not lose what is typed.
  const act = async (action: () => Promise<api.ActionResult[]>, tell = false): Promise<boolean> => {
    const from = dialog;
    if (from && sending.current === from) return false;
    sending.current = from;
    const done = await run(async () => {
      const results = await action();
      reportResults(results, nameOf);
      const good = results.filter((r) => r.error === null).length;
      if (tell && good > 0) notify(t("action.done", { count: good }));
    });
    if (sending.current === from) sending.current = undefined;
    if (done) setDialog((now) => (now === from ? undefined : now));
    return done;
  };
  const [opened, setOpened] = useState<Page[]>([]);
  if (KEPT.includes(page) && !opened.includes(page)) setOpened([...opened, page]);
  // The names of the programs are on the tiles too; the policy may change while the room is open.
  const loadLaunchers = useCallback(
    () => void run(async () => setLaunchers(await api.launchersGet(roomId))),
    [run, roomId],
  );
  useEffect(loadLaunchers, [loadLaunchers, page]);
  const startingExam = useRef(false);
  const startExam = async (next: api.Exam) => {
    // A second click must not start it again.
    if (startingExam.current) return;
    startingExam.current = true;
    await act(() => api.examStart(next));
    startingExam.current = false;
  };

  const enter = async (busy: api.Busy = "refuse") => {
    setDialog(undefined);
    setWorking(true);
    await run(async () => {
      const seating = await api.seatsGet(roomId);
      if (!seating.by_seats || seating.students.length === 0) return api.lessonStart(roomId, null, busy);
      setDialog({ kind: "start", seating, busy });
    });
    setWorking(false);
  };
  const enterWith = async (cls: string | null, busy: api.Busy) => {
    setDialog(undefined);
    setWorking(true);
    await run(() => api.lessonStart(roomId, cls, busy));
    setWorking(false);
  };
  // A free room belongs to whoever opens it, also when the one before goes out.
  const free = lesson === null && pcs.some((pc) => pc.connected);
  useEffect(() => {
    if (!free) return;
    const timer = setTimeout(() => void enter(), SETTLE_MS);
    return () => clearTimeout(timer);
  }, [free]);
  const interrupted = current && resume(current);
  useEffect(() => {
    if (interrupted === "go_on") void run(api.lessonGoOn);
    if (interrupted === "drop") void run(dropLesson);
  }, [interrupted, run, dropLesson]);
  const askStudent = (pc: api.PcInfo) =>
    run(async () => setDialog({ kind: "assign", pc, seating: await api.seatsGet(roomId) }));

  if (interrupted === "ask" && current && lesson?.asks)
    return <RestorePage room={room?.name ?? ""} snapshot={current} asks={lesson.asks} />;
  if (dialog?.kind === "start") {
    return (
      <ClassPage
        room={room?.name ?? ""}
        seating={dialog.seating}
        onStart={(cls) => void enterWith(cls, dialog.busy)}
        onLeave={() => void run(leaveRoom)}
      />
    );
  }
  return (
    <>
      {busyRoom && (
        <main className="flex min-h-0 flex-1 bg-sun">
          <div className="flex min-w-0 flex-1 flex-col items-start gap-5 overflow-y-auto px-14 pt-16 pb-12 max-lg:px-6 max-lg:pt-8">
            <h1 className="font-tall text-[7rem] leading-[0.88] font-black max-lg:text-7xl">{t("room.busy_title")}</h1>
            <p role="status" className="max-w-[34em] text-xl">
              {t("room.busy", { owner: lesson.owner_name ?? "" })}
              {someFree && ` (${busyPcs.map((pc) => pc.pc_name).join(", ")})`}
            </p>
            <div className="flex flex-wrap gap-2.5">
              <Button icon="back" onClick={() => void run(leaveRoom)}>
                {t("room.other")}
              </Button>
              {someFree && (
                <Button kind="on" disabled={working} onClick={() => setDialog({ kind: "skip" })}>
                  {t("lesson.skip", { count: freePcs })}
                </Button>
              )}
            </div>
            {admin && (
              <div className="mt-auto flex max-w-xl flex-col items-start gap-3 pt-10">
                <p>{t("lesson.force_help", { owner: lesson.owner_name ?? "" })}</p>
                <Button kind="on" disabled={working} onClick={() => setDialog({ kind: "force" })}>
                  {t("lesson.force")}
                </Button>
              </div>
            )}
          </div>
          <div aria-hidden className="w-[30%] max-w-105 shrink-0 overflow-hidden max-[61.25rem]:hidden">
            <RoomPicture scene="busy" />
          </div>
        </main>
      )}
      {!busyRoom && current && page === "room" && (
        <RoomScreens
          snapshot={current}
          launchers={launchers}
          onLaunchers={loadLaunchers}
          send={act}
          onAssign={(pc) => void askStudent(pc)}
        >
          {free && (
            <Note
              tone="grey"
              icon="room"
              role="note"
              action={
                <Button small disabled={working} onClick={() => void enter()}>
                  {t("lesson.start")}
                </Button>
              }
            >
              {t("room.none")}
            </Note>
          )}
          {noRelay && (
            <Note tone="red" role="alert">
              {t("net.relay_down")}
            </Note>
          )}
          {quiz?.running === false && (
            <Note tone="pink" icon="poll" action={<Button kind="secondary" small onClick={() => openPage("quiz")}>{t("quiz.results")}</Button>}>
              {t("quiz.finished")}
            </Note>
          )}
          {exam && exam.ended_ms !== null && (
            <Note tone="grey" icon="exam" action={<Button kind="secondary" small onClick={() => openPage("exam")}>{t("exam.results")}</Button>}>
              {t("exam.finished")}
            </Note>
          )}
          {pcs.length === 0 && (
            <div className="mx-auto mt-12 max-w-md rounded-md bg-white p-7 shadow-pop">
              <h2 className="text-xl font-extrabold">{t("room.empty_title")}</h2>
              <p className="mt-2">{t("room.empty")}</p>
              <div className="mt-4 flex flex-wrap gap-2">
                {admin && (
                  <Button icon="plus" onClick={() => openPage("admin")}>
                    {t("room.connect")}
                  </Button>
                )}
                <Button kind="secondary" onClick={() => void run(leaveRoom)}>
                  {t("room.other")}
                </Button>
              </div>
            </div>
          )}
        </RoomScreens>
      )}
      {!busyRoom && current && page === "web" && <InternetPanel snapshot={current} act={act} />}
      {!busyRoom && current && page === "apps" && <AppsPanel snapshot={current} launchers={launchers} act={act} />}
      {!busyRoom && current && opened.map((name) => (
        <div key={name} hidden={page !== name} className="flex min-h-0 flex-1 flex-col">
          {name === "seats" && <SeatsPage roomId={roomId} pcs={pcs} cls={lesson?.class ?? null} onAssign={(pc) => void askStudent(pc)} />}
          {name === "files" && <FilesPanel snapshot={current} active={page === name} />}
          {name === "quiz" &&
            (quiz === null ? (
              <QuizModal snapshot={current} onStart={(test) => void act(() => api.quizStart("all", test))} />
            ) : quiz.running ? (
              <QuizProgress quiz={quiz} pcs={pcs} />
            ) : (
              <QuizResults />
            ))}
          {name === "exam" &&
            (exam === null ? (
              <ExamModal snapshot={current} launchers={launchers ?? []} onStart={(next) => void startExam(next)} />
            ) : (
              <ExamResults exam={exam} pcs={pcs} launchers={launchers ?? []} act={act} />
            ))}
        </div>
      ))}

      {dialog?.kind === "skip" && someFree && (
        <ConfirmModal
          title={t("lesson.skip", { count: freePcs })}
          action={t("room.enter")}
          onConfirm={() => void enter("skip")}
          onClose={() => setDialog(undefined)}
        >
          <p>{t("lesson.skip_confirm", { owner: lesson?.owner_name ?? "" })}</p>
        </ConfirmModal>
      )}
      {dialog?.kind === "force" && (
        <ConfirmModal
          title={t("lesson.force")}
          action={t("lesson.force")}
          danger
          onConfirm={() => void enter("force")}
          onClose={() => setDialog(undefined)}
        >
          <p>{t("lesson.force_confirm", { owner: lesson?.owner_name ?? "" })}</p>
        </ConfirmModal>
      )}
      {dialog?.kind === "assign" && (
        <AssignModal
          pc={dialog.pc}
          seating={dialog.seating}
          cls={lesson?.class ?? null}
          onAssign={(id) => void act(() => api.studentAssign(dialog.pc.agent_pk, id))}
          onLogout={dialog.pc.student ? () => void act(() => api.studentLogout([dialog.pc.agent_pk])) : undefined}
          onClose={() => setDialog(undefined)}
        />
      )}
    </>
  );
}
