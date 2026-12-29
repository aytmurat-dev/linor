import { Button, Icon, Mark, ModalPlace, t, type IconName, type TextKey } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { examRuns, reportResults, useStore, type Page } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { EndExamModal } from "./ExamModals";

const NAV: [Page, TextKey][] = [
  ["room", "nav.room"],
  ["web", "nav.sites"],
  ["apps", "apps.title"],
  ["quiz", "quiz.title"],
  ["exam", "nav.exam"],
  ["files", "nav.files"],
  ["reports", "nav.history"],
];
const SIDE: [Page, IconName, TextKey][] = [
  ["admin", "admin", "admin.title"],
  ["settings", "settings", "settings.title"],
];

/** Going out gives the room back; a running exam has a question of its own. */
function Leave() {
  const { snapshot, run, leaveRoom } = useStore();
  const [asks, setAsks] = useState(false);
  const exam = snapshot?.exam;
  const close = () => setAsks(false);
  const endExam = () =>
    run(async () => {
      const results = await api.examEnd();
      reportResults(results, (pk) => snapshot?.pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk);
    });
  return (
    <div className="relative ml-2">
      <Button kind="secondary" small icon="leave" title={t("lesson.end")} aria-expanded={asks} onClick={() => setAsks(!asks)}>
        <span className="max-lg:sr-only">{t("lesson.end")}</span>
      </Button>
      {asks && (
        <div className="absolute top-full right-0 z-30 mt-2">
          <ModalPlace value="beside">
            {exam && examRuns(snapshot) ? (
              <EndExamModal
                title={t("lesson.end")}
                exam={exam}
                onEnd={(both) =>
                  void (async () => {
                    if (!both || (await endExam())) await run(leaveRoom);
                  })()
                }
                onClose={close}
              />
            ) : (
              <ConfirmModal
                title={t("room.leave_title")}
                action={t("lesson.end")}
                onConfirm={() => void run(leaveRoom)}
                onClose={close}
              >
                <p>{t("room.leave_confirm")}</p>
              </ConfirmModal>
            )}
          </ModalPlace>
        </div>
      )}
    </div>
  );
}

/** Where the teacher is, and everything else that can be opened. */
export function Topbar() {
  const { status, rooms, selectedRoom, snapshot, page, openPage, run, leaveRoom } = useStore();
  const room = rooms.find((r) => r.room_id === selectedRoom);
  const mine = snapshot?.lesson?.mine === true;
  // The journal and the reports are two views of the same section.
  const current = page === "journal" ? "reports" : page;
  return (
    <div className="relative z-20 flex min-h-14.5 shrink-0 flex-wrap items-stretch bg-white pr-5 pl-6 max-lg:pr-3 max-lg:pl-4">
      {/* A room in use is left with the button at the right, after its question. */}
      <button
        type="button"
        title={t(mine ? "nav.room" : "room.other")}
        onClick={() => (mine || !room ? openPage("room") : void run(leaveRoom))}
        className="-ml-2.5 flex min-w-0 items-center gap-3 px-2.5 text-xl font-extrabold hover:bg-ground"
      >
        <Mark />
        <span className="max-w-48 truncate">{room?.name ?? t("nav.choose")}</span>
        {!mine && room && <Icon name="down" className="size-4" />}
      </button>
      <nav aria-label={t("nav.label")} className="flex min-w-0 flex-1 flex-wrap items-stretch">
        <div className="ml-4 flex flex-wrap max-lg:ml-1">
          {NAV.map(([name, text]) => (
            <button
              key={name}
              type="button"
              aria-current={current === name ? "page" : undefined}
              onClick={() => openPage(name)}
              className="flex min-h-14.5 items-center border-b-4 border-transparent px-3.5 pt-1 font-semibold text-muted hover:bg-ground hover:text-ink aria-[current=page]:border-ink aria-[current=page]:font-extrabold aria-[current=page]:text-ink max-xl:px-2.5 max-lg:px-2 max-lg:text-[0.9375rem]"
            >
              {t(text)}
            </button>
          ))}
        </div>
        <div className="ml-auto flex items-center gap-1">
          {SIDE.filter(([name]) => name !== "admin" || status?.access !== "none").map(([name, icon, text]) => (
            <button
              key={name}
              type="button"
              aria-label={t(text)}
              title={t(text)}
              aria-current={page === name ? "page" : undefined}
              onClick={() => openPage(name)}
              className="flex h-10 items-center gap-2 rounded-md px-2.5 text-[0.9375rem] font-semibold text-muted hover:bg-ground hover:text-ink aria-[current=page]:font-extrabold aria-[current=page]:text-ink"
            >
              <Icon name={icon} className="size-4.5" />
              <span className="max-xl:hidden">{t(text)}</span>
            </button>
          ))}
          {mine && <Leave />}
        </div>
      </nav>
    </div>
  );
}
