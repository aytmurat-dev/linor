import { Button, t, Toasts } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "./api";
import { ConfirmModal } from "./components/ConfirmModal";
import { EndExamModal } from "./components/ExamModals";
import { OnAir } from "./components/OnAir";
import { PasswordModal } from "./components/PasswordModal";
import { PinsModal } from "./components/PinsModal";
import { Sidebar } from "./components/Sidebar";
import { AdminPage } from "./pages/AdminPage";
import { JournalPage } from "./pages/JournalPage";
import { ReportsPage } from "./pages/ReportsPage";
import { RoomPage } from "./pages/RoomPage";
import { Wizard } from "./pages/Wizard";
import { putPicture } from "./pictures";
import { hideNotice, showRoom, useNotices, useStore } from "./store";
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

/** The backup was restored, and nobody has said what became of the old computer (V17SC-04). */
function Former({ permit }: { permit: string }) {
  const { run, refresh } = useStore();
  const act = (action: () => Promise<void>) =>
    void run(async () => {
      await action();
      await refresh();
    });
  return (
    <div role="alert" className="flex items-center gap-4 border-b border-line bg-warn/10 px-6 py-2 text-warn">
      <p className="flex-1">
        <strong className="font-medium">{t("wizard.former_title")}</strong> {t("wizard.former_text")}
      </p>
      <Button kind="secondary" onClick={() => act(api.formerKeep)}>
        {t("wizard.former_no")}
      </Button>
      <Button onClick={() => act(() => api.permitRevoke(permit))}>{t("wizard.former_yes")}</Button>
    </div>
  );
}

const PERMIT_WARN_MS = 30 * 86_400_000;

function Main() {
  const { status, page, adminUnlocked, selectedRoom, openAdmin } = useStore();
  const [now] = useState(Date.now);
  const until = status?.permit_until_ms ?? null;
  return (
    <div className="flex h-full flex-col">
      <OnAir />
      {status?.db_damaged === true && (
        <p role="alert" className="border-b border-line bg-danger/10 px-6 py-2 text-danger">
          {t("error.db_damaged")}
        </p>
      )}
      {status?.backup_stale === true && (
        <button
          type="button"
          onClick={openAdmin}
          className="border-b border-line bg-warn/10 px-6 py-2 text-left text-warn hover:underline"
        >
          {t("backup.stale")}
        </button>
      )}
      {status?.revocations_stale === true && (
        <div role="alert" className="flex items-center gap-4 border-b border-line bg-warn/10 px-6 py-2 text-warn">
          <p className="flex-1">{t("revocations.stale")}</p>
          <Button kind="secondary" onClick={reissueRevocations}>
            {t("revocations.reissue")}
          </Button>
        </div>
      )}
      {status?.former_permit && <Former permit={status.former_permit} />}
      {status?.key_lost === true && (
        <div role="alert" className="flex items-center gap-4 border-b border-line bg-warn/10 px-6 py-2 text-warn">
          <p className="flex-1">{t(status.access === "owner" ? "permit.key_lost_owner" : "permit.key_lost")}</p>
          {status.access === "owner" ? (
            <Button kind="secondary" onClick={openAdmin}>
              {t("admin.unlock")}
            </Button>
          ) : (
            <Button kind="secondary" onClick={askAgain}>
              {t("wizard.ask_save")}
            </Button>
          )}
        </div>
      )}
      {status?.unknown_room === true && (
        <p role="alert" className="border-b border-line bg-warn/10 px-6 py-2 text-warn">
          {t("permit.unknown_room")}
        </p>
      )}
      {until !== null && until - now < PERMIT_WARN_MS && (
        <p role="alert" className="border-b border-line bg-warn/10 px-6 py-2 text-warn">
          {t(until < now ? "permit.ended" : "permit.ends", { date: dateText(until) })}
        </p>
      )}
      <div className="flex min-h-0 flex-1">
        <Sidebar />
        {page === "admin" && adminUnlocked ? (
          <AdminPage />
        ) : page === "journal" ? (
          <JournalPage />
        ) : page === "reports" ? (
          <ReportsPage />
        ) : selectedRoom === null ? (
          <main className="p-6 text-muted">{t("room.none")}</main>
        ) : (
          <RoomPage key={selectedRoom} roomId={selectedRoom} />
        )}
      </div>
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
      api.onCloseAsked(() => useStore.setState({ closeAsked: true })),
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
      {closeAsked && exam?.ended_ms !== null && (
        <ConfirmModal
          title={t("lesson.close_title")}
          action={t("lesson.end_and_close")}
          danger
          onConfirm={() => {
            useStore.setState({ closeAsked: false });
            void run(api.appQuit);
          }}
          onClose={() => useStore.setState({ closeAsked: false })}
        >
          <p>{t("lesson.close_confirm")}</p>
        </ConfirmModal>
      )}
      {pins && <PinsModal cards={pins} onClose={() => useStore.setState({ pins: null })} />}
      <Toasts items={notices} onDone={hideNotice} />
    </>
  );
}
