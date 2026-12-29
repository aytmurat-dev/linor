import { Button, Note, t, Toasts } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "./api";
import { Band } from "./components/Band";
import { EndExamModal } from "./components/ExamModals";
import { PasswordModal } from "./components/PasswordModal";
import { PinsModal } from "./components/PinsModal";
import { Topbar } from "./components/Topbar";
import { AdminPage } from "./pages/AdminPage";
import { JournalPage } from "./pages/JournalPage";
import { ReportsPage } from "./pages/ReportsPage";
import { RoomChooser } from "./pages/RoomChooser";
import { RoomPage } from "./pages/RoomPage";
import { SettingsPage } from "./pages/SettingsPage";
import { Wizard } from "./pages/Wizard";
import { putPicture } from "./pictures";
import { examRuns, hideNotice, showRoom, useNotices, useStore, type Page } from "./store";
import { dateText } from "./text";

function reissueRevocations() {
  const { run, refresh, notify } = useStore.getState();
  void run(async () => {
    await api.revocationsReissue();
    await refresh();
    notify(t("revocations.reissued"));
  });
}

/** Windows did not open the key any more: the administrator has to give a new permit. */
function askAgain() {
  const { run, settings, notify } = useStore.getState();
  void run(async () => {
    const path = await api.chooseTeacherTarget(settings.my_name);
    if (path === null) return;
    await api.permitAsk(settings.my_name, path);
    notify(t("permit.asked"));
  });
}

/** A message over the whole window. */
const STRIP = "rounded-none border-b border-line px-6";

/** The backup was restored, and nobody has said what became of the old computer (V17SC-04). */
function Former({ permit }: { permit: string }) {
  const { run, refresh } = useStore();
  const act = (action: () => Promise<void>) =>
    void run(async () => {
      await action();
      await refresh();
    });
  return (
    <Note
      role="alert"
      className={STRIP}
      action={
        <>
          <Button small onClick={() => act(() => api.permitRevoke(permit))}>{t("wizard.former_yes")}</Button>
          <Button small kind="secondary" onClick={() => act(api.formerKeep)}>
            {t("wizard.former_no")}
          </Button>
        </>
      }
    >
      <strong>{t("wizard.former_title")}</strong> <span className="font-normal">{t("wizard.former_text")}</span>
    </Note>
  );
}

/** Pages that need no room. */
const REST: Page[] = ["admin", "journal", "reports", "settings"];
const PERMIT_WARN_MS = 30 * 86_400_000;

function Main() {
  const { status, page, adminUnlocked, selectedRoom, openAdmin } = useStore();
  const [now] = useState(Date.now);
  const until = status?.permit_until_ms ?? null;
  const button = (text: string, onClick: () => void) => (
    <Button small kind="secondary" onClick={onClick}>
      {text}
    </Button>
  );
  const choosing = selectedRoom === null && !REST.includes(page);
  return (
    <div className="flex h-full flex-col">
      {!choosing && <Topbar />}
      <Band />
      {status?.db_damaged === true && (
        <Note tone="red" role="alert" className={STRIP}>
          {t("error.db_damaged")}
        </Note>
      )}
      {status?.backup_stale === true && (
        <Note className={STRIP} action={button(t("backup.export"), openAdmin)}>
          {t("backup.stale")}
        </Note>
      )}
      {status?.revocations_stale === true && (
        <Note role="alert" className={STRIP} action={button(t("revocations.reissue"), reissueRevocations)}>
          {t("revocations.stale")}
        </Note>
      )}
      {status?.former_permit && <Former permit={status.former_permit} />}
      {status?.key_lost === true && (
        <Note
          role="alert"
          className={STRIP}
          action={status.access === "owner" ? button(t("admin.unlock"), openAdmin) : button(t("wizard.ask_save"), askAgain)}
        >
          {t(status.access === "owner" ? "permit.key_lost_owner" : "permit.key_lost")}
        </Note>
      )}
      {status?.unknown_room === true && (
        <Note role="alert" className={STRIP}>
          {t("permit.unknown_room")}
        </Note>
      )}
      {until !== null && until - now < PERMIT_WARN_MS && (
        <Note role="alert" className={STRIP}>
          {t(until < now ? "permit.ended" : "permit.ends", { date: dateText(until) })}
        </Note>
      )}
      {page === "admin" && adminUnlocked ? (
        <AdminPage />
      ) : page === "journal" ? (
        <JournalPage />
      ) : page === "reports" ? (
        <ReportsPage />
      ) : page === "settings" ? (
        <SettingsPage />
      ) : selectedRoom === null ? (
        <RoomChooser />
      ) : (
        <RoomPage key={selectedRoom} roomId={selectedRoom} />
      )}
    </div>
  );
}

export function App() {
  const { status, unlocking, closeAsked, pins, run, refresh } = useStore();
  const exam = useStore((s) => s.snapshot?.exam);
  // The wizard goes on after the organization is created.
  const [wizard, setWizard] = useState(false);
  const [started, setStarted] = useState(false);
  const notices = useNotices();

  useEffect(() => {
    const stops = [
      api.onRoomState(showRoom),
      api.onAdminLocked(() => 
        useStore.setState((s) => ({
          adminUnlocked: false,
          page: s.page === "admin" ? "room" : s.page,
        })),
      ),
      api.onRevocationsStale((stale) =>
        useStore.setState((s) => ({ status: s.status && { ...s.status, revocations_stale: stale } })),
      ),
      api.onDbDamaged(() => useStore.setState((s) => ({ status: s.status && { ...s.status, db_damaged: true } }))),
      api.onTakenOver((name) => useStore.getState().notify(t("lesson.taken_over", { name }), "error")),
      api.onCloseAsked(() => {
        // Only an exam needs an answer: the rest ends with the application.
        if (examRuns(useStore.getState().snapshot)) useStore.setState({ closeAsked: true });
        else void run(api.appQuit);
      }),
    ];
    void run(() => api.thumbsOpen(putPicture));
    return () => stops.forEach((stop) => void stop.then((f) => f()));
  }, [run]);

  const start = useCallback(async () => {
    setStarted(false);
    await run(async () => {
      await refresh();
      setWizard(useStore.getState().status?.configured === false);
    });
    setStarted(true);
  }, [run, refresh]);
  useEffect(() => void start(), [start]);

  const finishWizard = () =>
    run(async () => {
      // Whoever sits here later must know the password.
      await api.adminLock();
      await refresh();
      setWizard(false);
    });

  return (
    <>
      {status === null && started && (
        <main role="alert" className="flex h-full flex-col items-center justify-center gap-4 p-6">
          <p>{t("common.not_started")}</p>
          <Button onClick={() => void start()}>{t("common.retry")}</Button>
        </main>
      )}
      {status !== null && (wizard ? <Wizard onDone={() => void finishWizard()} /> : <Main />)}
      {unlocking && (
        <PasswordModal
          onUnlocked={unlocking.done}
          onClose={() => {
            useStore.setState({ unlocking: null });
            unlocking.cancelled();
          }}
        />
      )}
      {closeAsked && exam && exam.ended_ms === null && (
        <EndExamModal
          title={t("lesson.close_title")}
          exam={exam}
          onEnd={(both) => {
            useStore.setState({ closeAsked: false });
            void run(async () => {
              if (both) await api.examEnd();
              await api.appQuit();
            });
          }}
          onClose={() => useStore.setState({ closeAsked: false })}
        />
      )}
      {pins && <PinsModal cards={pins} onClose={() => useStore.setState({ pins: null })} />}
      <Toasts items={notices} onDone={hideNotice} />
    </>
  );
}
