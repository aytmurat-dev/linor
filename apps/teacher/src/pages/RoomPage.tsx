import type { PowerAction } from "@linor/proto";
import { Button, Modal, t } from "@linor/ui-kit";
import { useEffect, useRef, useState, type MouseEvent } from "react";
import * as api from "../api";
import { AttendanceModal } from "../components/AttendanceModal";
import { DemoModal, LockModal, MessageModal, PowerModal } from "../components/ActionModals";
import { ConfirmModal } from "../components/ConfirmModal";
import { Menu, type MenuItem } from "../components/Menu";
import { EndExamModal, ExamModal, ExamResults } from "../components/ExamModals";
import { FilesModal } from "../components/FilesModal";
import { InternetPanel } from "../components/InternetPanel";
import { Hands, Requests } from "../components/LessonParts";
import { PcCard } from "../components/PcCard";
import { PcPanel } from "../components/PcPanel";
import { QuizModal, QuizProgress, QuizResults } from "../components/QuizModals";
import { RoomLayout } from "../components/RoomLayout";
import { AssignModal, SeatingModal, StartModal } from "../components/SeatingModal";
import { CloseModal, RunModal, SiteModal } from "../components/ToolModals";
import { micStart, micStop } from "../mic";
import { reportResults, useStore } from "../store";
import { clock, dateTime, mbps } from "../text";
import { useVisibleCards } from "../visible";

const POWER: PowerAction[] = ["shutdown", "restart", "logoff"];
/** Time for students to save their work after the notice on their screen. */
const POWER_DELAY_S = 30;

/** Width of a card with a picture in pixels (4.2.8). */
const SIZES = [["small", 160], ["medium", 240], ["large", 320]] as const;
const VIEWS = ["grid", "layout"] as const;

const CHOICE =
  "border border-line bg-white px-2.5 py-1.5 -ml-px first:ml-0 first:rounded-l-md last:rounded-r-md hover:bg-ground aria-pressed:bg-accent/10 aria-pressed:font-medium";

type Dialog = { kind: "start"; seating: api.Seating; busy: api.Busy } | { kind: "force" } | { kind: "assign"; pc: api.PcInfo; seating: api.Seating } | { kind: "files"; collect: boolean } | { kind: "site" } | { kind: "quiz" } | { kind: "exam"; form: boolean } | { kind: "end_exam" } | { kind: "attendance" } | { kind: "close" } | { kind: "run"; launchers: api.LauncherInfo[] } | { kind: "demo" } | { kind: "lock" } | { kind: "message" } | { kind: "seating" } | { kind: "power"; action: PowerAction };

export function elapsed(fromMs: number, nowMs: number): string {
  const s = Math.max(0, Math.floor((nowMs - fromMs) / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  const minutes = `${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
  return s >= 3600 ? `${Math.floor(s / 3600)}:${minutes}` : minutes;
}

function Elapsed({ from }: { from: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return <span className="tabular-nums">{elapsed(from, now)}</span>;
}

export function RoomPage({ roomId }: { roomId: string }) {
  const { rooms, snapshot, run, notify } = useStore();
  const [selection, setSelection] = useState<string[]>([]);
  /** Computer shown in the side panel (2.8.8). */
  const admin = useStore((s) => s.status !== null && s.status.access !== "none");
  const [opened, setOpened] = useState<string>();
  /** The side panel on a narrow screen, where it does not stay open (H08-01). */
  const [panel, setPanel] = useState(false);
  const [dialog, setDialog] = useState<Dialog>();
  const [menu, setMenu] = useState<{ x: number; y: number; items: MenuItem[] }>();
  const [working, setWorking] = useState(false);
  const [view, setView] = useState<(typeof VIEWS)[number]>("grid");
  const [cardWidth, setCardWidth] = useState<number>(SIZES[0][1]);

  const room = rooms.find((r) => r.room_id === roomId);
  const current = snapshot?.room_id === roomId ? snapshot : null;
  const pcs = current?.pcs ?? [];
  const lesson = current?.lesson ?? null;
  const mine = lesson?.mine === true;
  const thumbs = mine && current?.thumbs === true;
  const demo = current?.demo ?? null;
  const voice = mine && current?.audio === true;
  const quiz = current?.quiz ?? null;
  const exam = current?.exam ?? null;
  const busyRoom = lesson !== null && !mine;
  const busyPcs = pcs.filter((pc) => pc.busy_owner !== null);
  const someFree = busyRoom && pcs.some((pc) => pc.connected && pc.busy_owner === null);
  const cards = useVisibleCards(pcs.map((pc) => pc.agent_pk), view);
  const overInternet = pcs.some((pc) => pc.path === "net");
  const noRelay = current?.relay === false && pcs.length > 0 && !pcs.some((pc) => pc.online);

  // A computer may leave the room while it is selected.
  const selected = selection.filter((pk) => pcs.some((pc) => pc.agent_pk === pk));
  const openedPc = pcs.find((pc) => pc.agent_pk === opened);
  // An empty list is refused; it must not become the whole room.
  const some = selection.length > 0;
  const targets: api.Targets = some ? selected : "all";
  const count = some ? selected.length : pcs.filter((pc) => pc.in_lesson).length;
  const outside = mine && !lesson.asks ? pcs.filter((pc) => pc.online && !pc.in_lesson) : [];
  const asking = pcs.filter((pc) => pc.hand_ms !== null).length + (current?.requests.length ?? 0);
  const nameOf = (pk: string) => pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk;

  /** The dialog whose answer is awaited: a second click must not send it again. */
  const sending = useRef<Dialog>(undefined);
  // The dialog stays until the action has worked, so a refusal does not lose what is typed.
  const act = async (action: () => Promise<api.ActionResult[]>) => {
    setMenu(undefined);
    if (dialog && sending.current === dialog) return;
    sending.current = dialog;
    const done = await run(async () => {
      const results = await action();
      reportResults(results, nameOf);
    });
    if (sending.current === dialog) sending.current = undefined;
    if (done) setDialog((now) => (now === dialog ? undefined : now));
  };
  // The dialog stays and shows the answers.
  const startQuiz = (test: api.Quiz) =>
    run(async () => {
      const results = await api.quizStart(targets, test);
      reportResults(results, nameOf);
    });
  // The dialog stays and shows the summary.
  const endExam = async () => {
    const results = await api.examEnd();
    reportResults(results, nameOf);
  };
  const unlock = () => act(() => api.lockSet(targets, { on: false, text: "" }));
  const show = (next: Dialog) => {
    setMenu(undefined);
    setDialog(next);
  };
  const powerItems = (): MenuItem[] =>
    POWER.map((action) => ({
      text: t(`power.do_${action}`),
      disabled: !mine,
      onClick: () => show({ kind: "power", action }),
    }));

  const toolItems = (): MenuItem[] => [
    { text: t("tools.site"), onClick: () => show({ kind: "site" }) },
    {
      text: t("tools.run"),
      onClick: () => void run(async () => show({ kind: "run", launchers: await api.launchersGet(roomId) })),
    },
    { text: t("tools.close"), onClick: () => show({ kind: "close" }) },
    { text: t("tools.mute"), onClick: () => void act(() => api.soundMute(targets, true)) },
    { text: t("tools.unmute"), onClick: () => void act(() => api.soundMute(targets, false)) },
  ];
  const openItems = (e: MouseEvent, items: MenuItem[]) => {
    const rect = e.currentTarget.getBoundingClientRect();
    setMenu({ x: rect.left, y: rect.bottom + 4, items });
  };

  const toggleLesson = async (busy: api.Busy = "refuse") => {
    setDialog(undefined);
    setWorking(true);
    await run(async () => {
      if (mine) {
        const silent = await api.lessonEnd();
        const list = silent.map(nameOf).join(", ");
        if (silent.length > 0) notify(t("lesson.not_confirmed", { list }), "error");
        return;
      }
      const seating = await api.seatsGet(roomId);
      if (seating.students.length === 0) return api.lessonStart(roomId, null, busy);
      show({ kind: "start", seating, busy });
    });
    setWorking(false);
  };
  const startLesson = async (cls: string | null, busy: api.Busy) => {
    setDialog(undefined);
    setWorking(true);
    await run(() => api.lessonStart(roomId, cls, busy));
    setWorking(false);
  };
  const openView = (pk: string) => {
    setMenu(undefined);
    void run(() => api.viewWindow(pk));
  };

  const select = (e: MouseEvent, pk: string) => {
    e.stopPropagation();
    if (!e.ctrlKey) {
      setSelection([pk]);
      setOpened(pk);
    } else if (selected.includes(pk)) setSelection(selected.filter((x) => x !== pk));
    else setSelection([...selected, pk]);
  };
  const openMenu = (e: MouseEvent, pc: api.PcInfo) => {
    e.preventDefault();
    if (!selected.includes(pc.agent_pk)) setSelection([pc.agent_pk]);
    setMenu({
      x: e.clientX,
      y: e.clientY,
      items: [
        { text: t("view.open"), disabled: !mine, onClick: () => openView(pc.agent_pk) },
        pc.locked
          ? { text: t("room.unlock"), disabled: !mine, onClick: () => void unlockMenu(pc) }
          : { text: t("room.lock"), disabled: !mine, onClick: () => show({ kind: "lock" }) },
        { text: t("room.message"), disabled: !mine, onClick: () => show({ kind: "message" }) },
        { text: t("student.assign"), disabled: !mine, onClick: () => void askStudent(pc) },
        {
          text: t("student.logout"),
          disabled: !mine || pc.student === null,
          onClick: () => void act(() => api.studentLogout([pc.agent_pk])),
        },
        ...powerItems(),
      ],
    });
  };
  const askStudent = (pc: api.PcInfo) =>
    run(async () => show({ kind: "assign", pc, seating: await api.seatsGet(roomId) }));
  // The menu was built before the selection changed, so it takes the targets again.
  const unlockMenu = (pc: api.PcInfo) => {
    const list = selected.includes(pc.agent_pk) ? selected : [pc.agent_pk];
    return act(() => api.lockSet(list, { on: false, text: "" }));
  };

  const card = (pc: api.PcInfo) => (
    <PcCard
      key={pc.agent_pk}
      pc={pc}
      quiz={quiz}
      exam={exam}
      selected={selected.includes(pc.agent_pk)}
      picture={thumbs}
      onClick={(e) => select(e, pc.agent_pk)}
      onOpen={mine ? () => openView(pc.agent_pk) : undefined}
      onMenu={(e) => openMenu(e, pc)}
    />
  );
  return (
    <main className="flex min-w-0 flex-1 flex-col">
      <header className="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-line bg-white px-6 py-3">
        <h1 className="min-w-0 truncate text-xl font-semibold">{room?.name}</h1>
        <span className="text-muted">
          {t("room.count", { online: pcs.filter((pc) => pc.online).length, total: pcs.length })}
        </span>
        <div className="ml-auto flex items-center gap-3">
          {mine && lesson.class !== null && <span className="font-medium">{lesson.class}</span>}
          {mine && lesson.started_ms !== null && <Elapsed from={lesson.started_ms} />}
          <Button
            kind={mine ? "danger" : "primary"}
            disabled={working || busyRoom}
            onClick={() =>
              mine && exam?.ended_ms === null ? show({ kind: "end_exam" }) : void toggleLesson()
            }
          >
            {mine ? t("lesson.end") : t("lesson.start")}
          </Button>
        </div>
      </header>
      {busyRoom && (
        <div role="status" className="flex items-center gap-4 border-b border-line bg-warn/10 px-6 py-2 text-warn">
          <p className="flex-1">
            {t("room.busy", { owner: lesson.owner_name ?? "" })}
            {someFree && ` (${busyPcs.map((pc) => pc.pc_name).join(", ")})`}
          </p>
          {someFree && (
            <Button kind="secondary" disabled={working} onClick={() => void toggleLesson("skip")}>
              {t("lesson.skip")}
            </Button>
          )}
          {admin && (
            <Button kind="secondary" disabled={working} onClick={() => show({ kind: "force" })}>
              {t("lesson.force")}
            </Button>
          )}
        </div>
      )}
      {outside.length > 0 && (
        <p role="status" className="border-b border-line bg-warn/10 px-6 py-2 text-warn">
          {t("room.not_in_lesson", { list: outside.map((pc) => pc.pc_name).join(", ") })}
        </p>
      )}
      {overInternet && (
        <p role="status" className="border-b border-line bg-warn/10 px-6 py-2 text-warn">
          {t("net.mode_banner")}
        </p>
      )}
      {noRelay && (
        <p role="alert" className="border-b border-line bg-danger/10 px-6 py-2 text-danger">
          {t("net.relay_down")}
        </p>
      )}
      {quiz && (
        <div role="status" className="flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-line bg-accent/10 px-6 py-2">
          <span className="font-medium">
            {quiz.running ? t("quiz.running", { at: quiz.at + 1, count: quiz.count }) : t("quiz.finished")}
          </span>
          <span className="tabular-nums">
            {quiz.running &&
              (quiz.waiting
                ? t("quiz.waiting")
                : t("quiz.answered", { count: Object.keys(quiz.answers).length, total: quiz.sent }))}
          </span>
          <Button kind="secondary" className="ml-auto" onClick={() => show({ kind: "quiz" })}>
            {t(quiz.running ? "quiz.show" : "quiz.results")}
          </Button>
        </div>
      )}
      {exam && (
        <div role="status" className="flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-line bg-warn/10 px-6 py-2">
          <span className="font-medium">
            {exam.ended_ms === null ? t("exam.running", { time: clock(exam.ends_ms) }) : t("exam.finished")}
          </span>
          <span className={exam.count > 0 ? "font-medium text-danger" : ""}>
            {t("exam.violations_count", { count: exam.count })}
          </span>
          <Button kind="secondary" className="ml-auto" onClick={() => show({ kind: "exam", form: exam === null })}>
            {t(exam.ended_ms === null ? "exam.show" : "exam.results")}
          </Button>
        </div>
      )}
      <div role="toolbar" className="flex flex-wrap items-center gap-2 px-6 py-3 max-lg:gap-1 max-lg:px-3 max-lg:py-2">
        <Button kind="secondary" disabled={!mine} onClick={() => show({ kind: "lock" })}>
          {some ? t("room.lock") : t("room.lock_all")}
        </Button>
        <Button kind="secondary" disabled={!mine} onClick={() => void unlock()}>
          {some ? t("room.unlock") : t("room.unlock_all")}
        </Button>
        <Button kind="secondary" disabled={!mine} onClick={() => show({ kind: "message" })}>
          {t("room.message")}
        </Button>
        <Button
          kind="secondary"
          disabled={!mine}
          aria-haspopup="menu"
          onClick={(e) => openItems(e, powerItems())}
        >
          {t("power.menu")}
        </Button>
        <Button
          kind="secondary"
          disabled={!mine}
          aria-haspopup="menu"
          onClick={(e) => openItems(e, toolItems())}
        >
          {t("tools.menu")}
        </Button>
        <Button
          kind="secondary"
          disabled={!mine || demo !== null}
          onClick={() => show({ kind: "demo" })}
        >
          {t("demo.button")}
        </Button>
        <Button
          kind="secondary"
          disabled={!mine}
          aria-pressed={voice}
          className="aria-pressed:border-accent aria-pressed:bg-accent/10"
          onClick={() => void run(voice ? micStop : () => micStart(() => notify(t("audio.lost"), "error")))}
        >
          {t("audio.button")}
        </Button>
        <Button kind="secondary" disabled={!mine} onClick={() => show({ kind: "quiz" })}>
          {t("quiz.title")}
        </Button>
        <Button kind="secondary" disabled={!mine} onClick={() => show({ kind: "exam", form: exam === null })}>
          {t("exam.title")}
        </Button>
        <Button kind="secondary" disabled={!mine} onClick={() => show({ kind: "files", collect: false })}>
          {t("files.push")}
        </Button>
        <Button kind="secondary" disabled={!mine} onClick={() => show({ kind: "files", collect: true })}>
          {t("files.collect")}
        </Button>
        <Button
          kind="secondary"
          disabled={!mine}
          aria-pressed={thumbs}
          className="aria-pressed:border-accent aria-pressed:bg-accent/10"
          onClick={() => void run(() => api.thumbsSet(!thumbs))}
        >
          {t("room.screens")}
        </Button>
        {thumbs && (
          <div role="group" aria-label={t("room.card_size")} className="flex">
            {SIZES.map(([name, width]) => (
              <button
                key={name}
                type="button"
                aria-pressed={cardWidth === width}
                onClick={() => setCardWidth(width)}
                className={CHOICE}
              >
                {t(`room.size_${name}`)}
              </button>
            ))}
          </div>
        )}
        <div role="group" aria-label={t("room.view")} className="flex">
          {VIEWS.map((name) => (
            <button key={name} type="button" aria-pressed={view === name} onClick={() => setView(name)} className={CHOICE}>
              {t(`room.view_${name}`)}
            </button>
          ))}
        </div>
        <Button kind="secondary" disabled={pcs.length === 0} onClick={() => show({ kind: "seating" })}>
          {t("seats.button")}
        </Button>
        <Button kind="secondary" onClick={() => show({ kind: "attendance" })}>
          {t("attendance.title")}
        </Button>
        <Button
          kind="secondary"
          aria-pressed={panel}
          className="aria-pressed:border-accent aria-pressed:bg-accent/10 lg:hidden"
          onClick={() => setPanel(!panel)}
        >
          {t("room.panel")}
          {asking > 0 && ` (${asking})`}
        </Button>
        {some && <span className="ml-2 text-muted">{t("room.selected", { count: selected.length })}</span>}
      </div>
      <div className="flex min-h-0 flex-1">
        <div
          ref={cards}
          className="min-w-0 flex-1 overflow-y-auto px-6 pt-1 pb-6"
          onClick={() => {
            setSelection([]);
            setOpened(undefined);
          }}
        >
          {pcs.length === 0 ? (
            <p className="max-w-prose pt-4 text-muted">{t("room.empty")}</p>
          ) : view === "layout" ? (
            <RoomLayout
              pcs={pcs}
              width={thumbs ? cardWidth : 180}
              picture={thumbs}
              card={card}
              onMove={(pk, seat) => run(() => api.pcSeatSet(pk, seat))}
            />
          ) : (
            <div
              className="grid gap-3"
              style={{
                gridTemplateColumns: `repeat(auto-fill, ${thumbs ? `${cardWidth}px` : "minmax(170px, 1fr)"})`,
              }}
            >
              {pcs.map(card)}
            </div>
          )}
        </div>
        {/* The key makes every panel start at its top. */}
        <aside
          key={openedPc?.agent_pk ?? ""}
          className={`w-80 shrink-0 overflow-y-auto border-l border-line bg-white p-4 max-lg:w-72 ${panel || openedPc ? "" : "max-lg:hidden"}`}
        >
          <Hands pcs={pcs} />
          {openedPc ? (
            <>
              {current && <Requests snapshot={current} act={act} />}
              <PcPanel key={openedPc.agent_pk} pc={openedPc} onClose={() => setOpened(undefined)} />
            </>
          ) : (
            current && <InternetPanel snapshot={current} act={act} />
          )}
        </aside>
      </div>
      {mine && (
        <footer className="border-t border-line bg-white px-6 py-1.5 text-xs text-muted tabular-nums">
          {t("room.speed", { speed: mbps(current?.kbps ?? 0) })}
        </footer>
      )}

      {menu && <Menu {...menu} onClose={() => setMenu(undefined)} />}
      {lesson?.asks && (
        // Escape is no answer.
        <Modal
          title={t("lesson.asks_title")}
          onClose={() => undefined}
          footer={
            <>
              <Button kind="secondary" disabled={working} onClick={() => void toggleLesson()}>
                {t("lesson.end")}
              </Button>
              <Button disabled={working} onClick={() => void run(api.lessonGoOn)}>
                {t("lesson.go_on")}
              </Button>
            </>
          }
        >
          <p>{t("lesson.asks", { time: dateTime(lesson.started_ms ?? 0) })}</p>
        </Modal>
      )}
      {dialog?.kind === "force" && (
        <ConfirmModal
          title={t("lesson.force")}
          action={t("lesson.force")}
          danger
          onConfirm={() => void toggleLesson("force")}
          onClose={() => setDialog(undefined)}
        >
          <p>{t("lesson.force_confirm", { owner: lesson?.owner_name ?? "" })}</p>
        </ConfirmModal>
      )}
      {dialog?.kind === "start" && (
        <StartModal
          seating={dialog.seating}
          onStart={(cls) => void startLesson(cls, dialog.busy)}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "assign" && (
        <AssignModal
          pc={dialog.pc}
          seating={dialog.seating}
          cls={lesson?.class ?? null}
          onAssign={(id) => void act(() => api.studentAssign(dialog.pc.agent_pk, id))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "attendance" && (
        <AttendanceModal
          roomId={roomId}
          news={pcs.map((pc) => pc.student?.id).join()}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "quiz" &&
        (quiz === null ? (
          <QuizModal onStart={(test) => void startQuiz(test)} onClose={() => setDialog(undefined)} />
        ) : quiz.running ? (
          <QuizProgress quiz={quiz} onClose={() => setDialog(undefined)} />
        ) : (
          <QuizResults onClose={() => setDialog(undefined)} />
        ))}
      {dialog?.kind === "exam" &&
        current &&
        (dialog.form || exam === null ? (
          <ExamModal
            snapshot={current}
            onStart={(next) => void act(() => api.examStart(next))}
            onClose={() => setDialog(undefined)}
          />
        ) : (
          <ExamResults exam={exam} onEnd={() => void run(endExam)} onClose={() => setDialog(undefined)} />
        ))}
      {dialog?.kind === "end_exam" && exam && (
        <EndExamModal
          title={t("lesson.end")}
          exam={exam}
          onEnd={(both) =>
            void (async () => {
              if (!both || (await run(endExam))) await toggleLesson();
            })()
          }
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "site" && (
        <SiteModal
          onOpen={(url) => void act(() => api.siteOpen(targets, url))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "run" && (
        <RunModal
          launchers={dialog.launchers}
          onRun={(id) => void act(() => api.appRun(targets, id))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "close" && (
        <CloseModal
          pcs={pcs}
          onCloseProgram={(exe) => void act(() => api.appClose(targets, exe))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "files" && (
        <FilesModal
          collect={dialog.collect}
          targets={targets}
          pcs={pcs}
          startedMs={lesson?.started_ms ?? Date.now()}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "seating" && (
        <SeatingModal roomId={roomId} pcs={pcs} onClose={() => setDialog(undefined)} />
      )}
      {dialog?.kind === "demo" && (
        <DemoModal
          selected={selected.length}
          onStart={(all, mode) => void act(() => api.demoStart(all ? "all" : selected, mode))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "lock" && (
        <LockModal
          onSend={(text) => void act(() => api.lockSet(targets, { on: true, text }))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "message" && (
        <MessageModal
          onSend={(text, duration) => void act(() => api.msgSend(targets, text, duration))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "power" && (
        <PowerModal
          action={dialog.action}
          count={count}
          onSend={() => void act(() => api.powerSend(targets, dialog.action, POWER_DELAY_S))}
          onClose={() => setDialog(undefined)}
        />
      )}
    </main>
  );
}
