import { Button, Icon, Mark, Modal, ModalPlace, t, type IconName, type TextKey } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { examRuns, reportResults, useStore, type Page } from "../store";
import { EndExamModal } from "./ExamModals";

const SIDE = [
  ["history", "history", "nav.history"],
  ["admin", "admin", "admin.title"],
  ["settings", "settings", "settings.title"],
] as const satisfies [Page, IconName, TextKey][];

/** Going out gives the room back; a running exam has a question of its own. */
export function LeaveQuestion({ onClose }: { onClose: () => void }) {
  const { snapshot, run, leaveRoom } = useStore();
  const exam = snapshot?.exam;
  const endExam = () =>
    run(async () => {
      const results = await api.examEnd();
      reportResults(results, (pk) => snapshot?.pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk);
    });
  if (exam && examRuns(snapshot))
    return (
      <EndExamModal
        title={t("exam.still_runs")}
        exam={exam}
        stay={t("room.stay")}
        onEnd={(both) =>
          void (async () => {
            if (!both || (await endExam())) await run(leaveRoom);
          })()
        }
        onClose={onClose}
      />
    );
  return (
    <Modal
      title={t("room.leave_title")}
      onClose={onClose}
      footer={
        <>
          <Button onClick={() => void run(leaveRoom)}>{t("room.leave")}</Button>
          <Button kind="secondary" onClick={onClose}>
            {t("room.stay_here")}
          </Button>
        </>
      }
    >
      <p>{t("room.leave_confirm")}</p>
    </Modal>
  );
}

/** A room that is not taken has nothing to lose. */
function Leave({ asks }: { asks: boolean }) {
  const { run, leaveRoom } = useStore();
  const [open, setOpen] = useState(false);
  return (
    <div className="relative">
      <Button
        kind="secondary"
        small
        icon="leave"
        title={t("lesson.end")}
        aria-expanded={asks ? open : undefined}
        onClick={() => (asks ? setOpen(!open) : void run(leaveRoom))}
      >
        <span className="max-lg:sr-only">{t("lesson.end")}</span>
      </Button>
      {asks && open && (
        <div className="absolute top-full right-0 z-30 mt-2">
          <ModalPlace value="beside">
            <LeaveQuestion onClose={() => setOpen(false)} />
          </ModalPlace>
        </div>
      )}
    </div>
  );
}

/** The history, the administration for those who have it, and the settings. `large`: on the page of the rooms. */
export function SideButtons({ large = false }: { large?: boolean }) {
  const { status, page, openPage, installAsks } = useStore();
  const shown = SIDE.filter(([name]) => (name === "admin" ? status?.access !== "none" : name !== "history" || !large));
  return shown.map(([name, icon, text]) => {
    const asks = name === "admin" ? installAsks : 0;
    const label = asks > 0 ? `${t(text)}: ${t("asks.title", { count: asks })}` : t(text);
    return (
    <button
      key={name}
      type="button"
      aria-label={label}
      title={label}
      aria-current={page === name ? "page" : undefined}
      onClick={() => openPage(name)}
      className={`relative flex shrink-0 items-center justify-center rounded-md border-[1.5px] border-ink transition-colors hover:bg-sunk aria-[current=page]:bg-ink aria-[current=page]:text-white ${large ? "size-11.5" : "size-10"}`}
    >
      <Icon name={icon} className={`stroke-[1.8] ${large ? "size-6.5" : "size-6"}`} />
      {asks > 0 && (
        <span aria-hidden className="absolute -top-2 -right-2 min-w-5.5 rounded-full bg-sun px-1.5 text-center text-sm leading-5.5 font-extrabold text-ink">
          {asks}
        </span>
      )}
    </button>
    );
  });
}

/** Which room this is, and what does not belong to it. */
export function Topbar() {
  const { rooms, selectedRoom, snapshot, page, openPage } = useStore();
  const room = rooms.find((r) => r.room_id === selectedRoom);
  const lesson = snapshot?.lesson ?? null;
  const taken = lesson !== null && !lesson.mine;
  return (
    <header
      className={`relative z-20 flex min-h-14.5 shrink-0 flex-wrap items-center gap-2 bg-white py-1.5 pr-5 pl-6 max-lg:pr-3 max-lg:pl-4 ${
        page === "history" || page === "settings" ? "border-b border-line" : ""
      }`}
    >
      <Mark />
      <strong className="ml-0.75 max-w-80 truncate text-xl font-extrabold">{room?.name ?? "Linor"}</strong>
      {lesson?.mine === true && lesson.class !== null && (
        <span className="truncate font-semibold text-muted">{t("room.class", { name: lesson.class })}</span>
      )}
      <div className="ml-auto flex items-center gap-2">
        {/* Without a room of one's own the band with the sections is not there. The other pages have an arrow. */}
        {page === "admin" && (!room || taken) && (
          <Button kind="secondary" small icon="back" onClick={() => openPage("room")}>
            {t(room ? "common.back" : "room.choose")}
          </Button>
        )}
        <SideButtons />
        {/* The page of a busy room has its own way out. */}
        {room && !taken && <Leave asks={lesson !== null} />}
      </div>
    </header>
  );
}
