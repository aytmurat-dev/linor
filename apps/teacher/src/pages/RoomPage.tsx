import type { PowerAction } from "@linor/proto";
import { Button, errorText, IconButton, Modal, ModalPlace, Note, Screens, Segments, t, type IconName, type TextKey } from "@linor/ui-kit";
import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import * as api from "../api";
import { MessageModal, PowerModal } from "../components/ActionModals";
import { AppsPanel } from "../components/AppsPanel";
import { ConfirmModal } from "../components/ConfirmModal";
import { ExamModal, ExamResults } from "../components/ExamModals";
import { FilesPanel } from "../components/FilesPanel";
import { InternetPanel } from "../components/InternetPanel";
import { Changes, Waiting } from "../components/LessonParts";
import { PAGE, PageHead } from "../components/PageHead";
import { PcCard } from "../components/PcCard";
import { PcPanel } from "../components/PcPanel";
import { QuizModal, QuizProgress, QuizResults } from "../components/QuizModals";
import { RoomLayout } from "../components/RoomLayout";
import { AssignModal, ClassPage, SeatingPage } from "../components/SeatingModal";
import { PowerMenu, ProgramsModal, SiteModal, SoundModal } from "../components/ToolModals";
import { lockScreens, reportResults, useStore } from "../store";
import { dateTime, mbps } from "../text";
import { useVisibleCards } from "../visible";

/** Time for students to save their work after the notice on their screen. */
const POWER_DELAY_S = 30;
/** Width of a card on the map in pixels; the places were stored for it. */
const CARD = 180;
type View = "grid" | "layout";

type Dialog = { kind: "start"; seating: api.Seating; busy: api.Busy } | { kind: "force" } | { kind: "assign"; pc: api.PcInfo; seating: api.Seating } | { kind: "seating" };
/** The open popover of the bar; a new object for every opening. */
type Tool = { kind: "message" | "site" | "program" | "sound" | "power" };

/** The computers connect one after another: a busy one must be seen before the room is taken. */
const SETTLE_MS = 1_000;

/** A button of the bar and what it opens above itself. */
function Act({ icon, text, open, right = false, disabled, onToggle, children }: {
  icon: IconName;
  text: TextKey;
  open: boolean;
  right?: boolean;
  disabled: boolean;
  onToggle: () => void;
  children: ReactNode;
}) {
  return (
    <div className={`relative ${right ? "ml-auto" : ""}`}>
      <Button kind="bare" icon={icon} className="px-2.5! max-lg:px-2!" disabled={disabled} aria-expanded={open} onClick={onToggle}>
        {t(text)}
      </Button>
      {open && (
        <div className={`absolute bottom-full z-30 mb-3.5 ${right ? "right-0" : "left-0"}`}>
          <ModalPlace value="beside">{children}</ModalPlace>
        </div>
      )}
    </div>
  );
}

export function RoomPage({ roomId }: { roomId: string }) {
  const { rooms, snapshot, page, openPage, run, notify, leaveRoom, selection } = useStore();
  const admin = useStore((s) => s.status !== null && s.status.access !== "none");
  const setSelection = (next: string[]) => useStore.setState({ selection: next });
  /** The side panel on a narrow screen, where it does not stay open (H08-01). */
  const [panel, setPanel] = useState(false);
  const [dialog, setDialog] = useState<Dialog>();
  const [tool, setTool] = useState<Tool>();
  const [power, setPower] = useState<PowerAction>();
  const [launchers, setLaunchers] = useState<api.LauncherInfo[]>();
  const [working, setWorking] = useState(false);
  const [chosenView, setView] = useState<View>();

  const room = rooms.find((r) => r.room_id === roomId);
  const current = snapshot?.room_id === roomId ? snapshot : null;
  const pcs = current?.pcs ?? [];
  const lesson = current?.lesson ?? null;
  const mine = lesson?.mine === true;
  const thumbs = mine && current?.thumbs === true;
  const demo = current?.demo ?? null;
  const quiz = current?.quiz ?? null;
  const exam = current?.exam ?? null;
  const busyRoom = lesson !== null && !mine;
  const busyPcs = pcs.filter((pc) => pc.busy_owner !== null);
  const someFree = busyRoom && pcs.some((pc) => pc.connected && pc.busy_owner === null);
  // Where the computers have their places, the map is the first thing to see.
  const view = chosenView ?? (pcs.some((pc) => pc.seat !== null) ? "layout" : "grid");
  const inRoom = page === "room" && !busyRoom;
  const cards = useVisibleCards(pcs.map((pc) => pc.agent_pk), inRoom ? view : page);
  const overInternet = pcs.some((pc) => pc.path === "net");
  const noRelay = current?.relay === false && pcs.length > 0 && !pcs.some((pc) => pc.online);

  // A computer may leave the room while it is selected.
  const selected = selection.filter((pk) => pcs.some((pc) => pc.agent_pk === pk));
  /** One chosen computer has the side panel (2.8.8). */
  const openedPc = selected.length === 1 ? pcs.find((pc) => pc.agent_pk === selected[0]) : undefined;
  // An empty list is refused; it must not become the whole room.
  const some = selection.length > 0;
  const targets: api.Targets = some ? selected : "all";
  const count = some ? selected.length : pcs.filter((pc) => pc.in_lesson).length;
  const outside = mine && !lesson.asks ? pcs.filter((pc) => pc.online && !pc.in_lesson) : [];
  const asking = pcs.filter((pc) => pc.hand_ms !== null).length + (current?.requests.length ?? 0);
  const nameOf = (pk: string) => pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk;

  /** What waits for its answer: a second click must not send it again. */
  const sending = useRef<Dialog | Tool>(undefined);
  // What is open stays until the action has worked, so a refusal does not lose what is typed.
  const act = async (action: () => Promise<api.ActionResult[]>, tell = false) => {
    const from = dialog ?? tool;
    if (from && sending.current === from) return;
    sending.current = from;
    const done = await run(async () => {
      const results = await action();
      reportResults(results, nameOf);
      const good = results.filter((r) => r.error === null).length;
      if (tell && good > 0) notify(t("action.done", { count: good }));
    });
    if (sending.current === from) sending.current = undefined;
    if (!done) return;
    setDialog((now) => (now === from ? undefined : now));
    setTool((now) => (now === from ? undefined : now));
  };
  /** The forms stay when another section opens: nothing that was typed is lost. */
  const [forms, setForms] = useState({ quiz: false, exam: false });
  if ((page === "quiz" || page === "exam") && !forms[page]) setForms({ ...forms, [page]: true });
  const closeForm = (name: keyof typeof forms) => {
    openPage("room");
    setForms((now) => ({ ...now, [name]: false }));
  };
  // The page stays and shows the answers.
  const startQuiz = (test: api.Quiz) =>
    run(async () => {
      const results = await api.quizStart(targets, test);
      reportResults(results, nameOf);
    });
  const startingExam = useRef(false);
  const startExam = async (next: api.Exam) => {
    // A second click must not start it again.
    if (startingExam.current) return;
    startingExam.current = true;
    await act(() => api.examStart(next));
    startingExam.current = false;
  };
  // The page stays and shows the summary.
  const endExam = async () => {
    const results = await api.examEnd();
    reportResults(results, nameOf);
  };
  const toggle = (kind: Tool["kind"]) => {
    setPower(undefined);
    setTool(tool?.kind === kind ? undefined : { kind });
    if (kind === "program") void run(async () => setLaunchers(await api.launchersGet(roomId)));
  };
  const closeTool = () => setTool(undefined);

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
  const openView = (pk: string) => void run(() => api.viewWindow(pk));
  const select = (e: MouseEvent, pk: string) => {
    e.stopPropagation();
    setSelection(selected.includes(pk) ? selected.filter((x) => x !== pk) : [...selected, pk]);
  };
  const askStudent = (pc: api.PcInfo) =>
    run(async () => setDialog({ kind: "assign", pc, seating: await api.seatsGet(roomId) }));
  /** Every computer of the lesson gets the screen of the teacher; else it is not known which. */
  const shownToAll = demo !== null && demo.targets >= pcs.filter((pc) => pc.in_lesson && pc.connected).length;

  const card = (pc: api.PcInfo) => (
    <PcCard
      key={pc.agent_pk}
      pc={pc}
      quiz={quiz}
      exam={exam}
      selected={selected.includes(pc.agent_pk)}
      picture={thumbs}
      shown={shownToAll && pc.in_lesson}
      onClick={(e) => select(e, pc.agent_pk)}
      onOpen={mine ? () => openView(pc.agent_pk) : undefined}
    />
  );

  if (dialog?.kind === "start") {
    return (
      <ClassPage
        room={room?.name ?? ""}
        seating={dialog.seating}
        onStart={(cls) => void enterWith(cls, dialog.busy)}
        onClose={() => setDialog(undefined)}
      />
    );
  }
  const tools = { disabled: !mine };
  const tooling = (kind: Tool["kind"]) => ({ ...tools, open: tool?.kind === kind, onToggle: () => toggle(kind) });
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
                <Button kind="on" disabled={working} onClick={() => void enter("skip")}>
                  {t("lesson.skip")}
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
          <div aria-hidden className="w-[30%] shrink-0 overflow-hidden max-lg:hidden">
            <Screens tone="yellow" seed={23} />
          </div>
        </main>
      )}
      {!busyRoom && !inRoom && !(mine && (page === "quiz" || page === "exam")) && (
        <main className={PAGE}>
          {current && page === "web" && <InternetPanel snapshot={current} act={act} />}
          {current && page === "apps" && <AppsPanel snapshot={current} act={act} />}
          {page === "files" && mine && (
            <FilesPanel targets={targets} pcs={pcs} startedMs={lesson.started_ms ?? 0} />
          )}
          {(page === "quiz" || page === "exam" || (page === "files" && !mine)) && (
            <PageHead
              title={t(page === "quiz" ? "quiz.title" : page === "exam" ? "nav.exam" : "nav.files")}
              help={errorText("no_lesson")}
            />
          )}
        </main>
      )}
      {mine && current && (
        <main hidden={page !== "quiz" && page !== "exam"} className={PAGE}>
          {forms.quiz && (
            <div hidden={page !== "quiz"} className="h-full">
              {quiz === null ? (
                <QuizModal onStart={(test) => void startQuiz(test)} onClose={() => closeForm("quiz")} />
              ) : quiz.running ? (
                <QuizProgress quiz={quiz} onClose={() => closeForm("quiz")} />
              ) : (
                <QuizResults onClose={() => closeForm("quiz")} />
              )}
            </div>
          )}
          {forms.exam && (
            <div hidden={page !== "exam"} className="h-full">
              {exam === null ? (
                <ExamModal snapshot={current} onStart={(next) => void startExam(next)} onClose={() => closeForm("exam")} />
              ) : (
                <ExamResults exam={exam} onEnd={() => void run(endExam)} onClose={() => closeForm("exam")} />
              )}
            </div>
          )}
        </main>
      )}
      {inRoom && dialog?.kind === "seating" && (
        <SeatingPage roomId={roomId} pcs={pcs} onClose={() => setDialog(undefined)} />
      )}
      {inRoom && dialog?.kind !== "seating" && (
        <main className="grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)_auto] grid-rows-[minmax(0,1fr)_auto] bg-ground">
          <div className="flex min-h-0 flex-col">
            <div className="flex flex-wrap items-center gap-x-4 gap-y-2.5 px-7 pt-6 pb-1 max-lg:px-4 max-lg:pt-4">
              <h1 className="text-xl font-extrabold">{lesson?.class ?? room?.name}</h1>
              {mine ? (
                <span className="text-muted max-xl:hidden">{t("room.pick_help")}</span>
              ) : (
                <span className="text-muted">
                  {t("room.count", { online: pcs.filter((pc) => pc.online).length, total: pcs.length })}
                </span>
              )}
              {free && (
                <Button small disabled={working} onClick={() => void enter()}>
                  {t("lesson.start")}
                </Button>
              )}
              <div className="ml-auto flex flex-wrap items-center gap-2">
                <Button kind="bare" small icon="seat" title={t("seats.button")} disabled={pcs.length === 0} onClick={() => setDialog({ kind: "seating" })}>
                  <span className="max-lg:sr-only">{t("seats.button")}</span>
                </Button>
                <Button
                  kind="bare"
                  small
                  icon="eye"
                  {...tools}
                  aria-pressed={thumbs}
                  title={thumbs ? t("room.speed", { speed: mbps(current?.kbps ?? 0) }) : t("room.pictures")}
                  className={thumbs ? "" : "text-muted line-through"}
                  onClick={() => void run(() => api.thumbsSet(!thumbs))}
                >
                  <span className="max-lg:sr-only">{t("room.pictures")}</span>
                </Button>
                <Segments
                  label={t("room.view")}
                  value={view}
                  options={[
                    { value: "layout", text: t("room.view_layout"), icon: "map" },
                    { value: "grid", text: t("room.view_grid"), icon: "grid" },
                  ]}
                  onChange={setView}
                />
                <Button
                  kind={panel ? "primary" : "secondary"}
                  small
                  icon="hand"
                  aria-pressed={panel}
                  className="lg:hidden"
                  onClick={() => setPanel(!panel)}
                >
                  {`${t("waiting.title")}: ${asking}`}
                </Button>
              </div>
            </div>
            <div
              ref={cards}
              className="relative min-h-0 flex-1 overflow-auto px-7 pt-4 pb-6 max-lg:px-4"
              onClick={() => setSelection([])}
            >
              <div className="mb-4 flex flex-col gap-2 empty:hidden">
                {outside.length > 0 && (
                  <Note>{t("room.not_in_lesson", { list: outside.map((pc) => pc.pc_name).join(", ") })}</Note>
                )}
                {overInternet && (
                  <Note tone="blue" icon="wifi">
                    {t("net.mode_banner")}
                  </Note>
                )}
                {noRelay && (
                  <Note tone="red" role="alert">
                    {t("net.relay_down")}
                  </Note>
                )}
                {quiz && !quiz.running && (
                  <Note tone="pink" icon="poll" action={<Button kind="secondary" small onClick={() => openPage("quiz")}>{t("quiz.results")}</Button>}>
                    {t("quiz.finished")}
                  </Note>
                )}
                {exam && exam.ended_ms !== null && (
                  <Note tone="grey" icon="exam" action={<Button kind="secondary" small onClick={() => openPage("exam")}>{t("exam.results")}</Button>}>
                    {t("exam.finished")}
                  </Note>
                )}
              </div>
              {current && pcs.length === 0 ? (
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
              ) : view === "layout" ? (
                <RoomLayout pcs={pcs} width={CARD} card={card} onMove={(pk, seat) => run(() => api.pcSeatSet(pk, seat))} />
              ) : (
                <div className="grid grid-cols-[repeat(auto-fill,minmax(13.5rem,1fr))] gap-x-4 gap-y-6 pt-3 pr-2">{pcs.map(card)}</div>
              )}
            </div>
          </div>
          <div
            role="toolbar"
            aria-label={t("dock.label")}
            className="relative z-10 flex min-h-17 shrink-0 flex-wrap items-center gap-x-1 gap-y-1 max-lg:gap-x-0 border-t-[1.5px] border-ink bg-white px-7 py-2.5 max-lg:order-last max-lg:col-span-2 max-lg:px-4"
          >
            <div className="mr-1 max-w-48 min-w-34 max-lg:max-w-30 max-lg:min-w-0 leading-tight">
              <strong aria-live="polite" className="block truncate text-[1.0625rem] font-extrabold">
                {!some ? t("dock.all") : openedPc ? (openedPc.student?.name ?? openedPc.pc_name) : t("room.selected", { count: selected.length })}
              </strong>
              <span className="block truncate text-sm text-muted">
                {!some ? t("rooms.pcs", { count }) : selected.map(nameOf).join(", ")}
              </span>
            </div>
            {some && (
              <>
                <IconButton icon="x" label={t("dock.clear")} onClick={() => setSelection([])} />
                <Button kind="bare" icon="lock" className="px-2.5! max-lg:px-2!" {...tools} onClick={() => void act(() => lockScreens(targets))}>
                  {t("dock.lock")}
                </Button>
                <Button
                  kind="bare"
                  icon="unlock"
                  className="px-2.5! max-lg:px-2!"
                  {...tools}
                  onClick={() => void act(() => api.lockSet(targets, { on: false, text: "" }))}
                >
                  {t("dock.unlock")}
                </Button>
              </>
            )}
            <Act icon="message" text="room.message" {...tooling("message")}>
              <MessageModal
                onSend={(text, duration) => void act(() => api.msgSend(targets, text, duration), true)}
                onClose={closeTool}
              />
            </Act>
            <Act icon="site" text="dock.site" {...tooling("site")}>
              <SiteModal onOpen={(url) => void act(() => api.siteOpen(targets, url), true)} onClose={closeTool} />
            </Act>
            <Act icon="run" text="dock.program" {...tooling("program")}>
              <ProgramsModal
                launchers={launchers}
                pcs={some ? pcs.filter((pc) => selected.includes(pc.agent_pk)) : pcs}
                onRun={(id) => void act(() => api.appRun(targets, id), true)}
                onCloseProgram={(exe) => void act(() => api.appClose(targets, exe), true)}
                onClose={closeTool}
              />
            </Act>
            <Act icon="mute" text="dock.sound" {...tooling("sound")}>
              <SoundModal onMute={(on) => void act(() => api.soundMute(targets, on), true)} onClose={closeTool} />
            </Act>
            <Act icon="power" text="power.menu" right {...tooling("power")}>
              {power === undefined ? (
                <PowerMenu onChoose={setPower} onClose={closeTool} />
              ) : (
                <PowerModal
                  action={power}
                  count={count}
                  onSend={() => void act(() => api.powerSend(targets, power, POWER_DELAY_S), true)}
                  onClose={closeTool}
                />
              )}
            </Act>
          </div>
          {/* The key makes every panel start at its top. */}
          <aside
            key={openedPc?.agent_pk ?? ""}
            aria-label={t("room.panel")}
            className={`flex w-79 flex-col gap-6 overflow-y-auto bg-white px-6 pt-7 pb-6 lg:row-span-2 lg:row-start-1 lg:col-start-2 max-lg:w-72 max-lg:px-4 ${panel || openedPc ? "" : "max-lg:hidden"}`}
          >
            {openedPc && (
              <PcPanel
                pc={openedPc}
                onClose={() => setSelection([])}
                onView={mine ? () => openView(openedPc.agent_pk) : undefined}
                onAssign={mine ? () => void askStudent(openedPc) : undefined}
                onLogout={mine && openedPc.student ? () => void act(() => api.studentLogout([openedPc.agent_pk])) : undefined}
              />
            )}
            {current && <Waiting snapshot={current} act={act} onPick={(pk) => setSelection([pk])} />}
            {current && mine && !openedPc && <Changes snapshot={current} />}
          </aside>
        </main>
      )}

      {lesson?.asks && (
        // Escape is no answer.
        <Modal
          title={t("lesson.asks_title")}
          onClose={() => undefined}
          footer={
            <>
              <Button disabled={working} onClick={() => void run(api.lessonGoOn)}>
                {t("lesson.go_on")}
              </Button>
              <Button kind="secondary" disabled={working} onClick={() => void run(async () => void (await api.lessonEnd()))}>
                {t("lesson.fresh")}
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
          onClose={() => setDialog(undefined)}
        />
      )}
    </>
  );
}
