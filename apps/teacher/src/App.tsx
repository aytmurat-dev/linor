import { Button, t, Toasts } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "./api";
import { Band } from "./components/Band";
import { ConfirmModal } from "./components/ConfirmModal";
import { EndExamModal } from "./components/ExamModals";
import { PasswordModal, PasswordPage } from "./components/PasswordModal";
import { PAGE } from "./components/PageHead";
import { RoomStrips, Strip } from "./components/Strips";
import { Topbar } from "./components/Topbar";
import { AdminPage } from "./pages/AdminPage";
import { HistoryPage } from "./pages/HistoryPage";
import { PinsPage } from "./pages/PinsPage";
import { RoomChooser } from "./pages/RoomChooser";
import { RoomPage } from "./pages/RoomPage";
import { SettingsPage } from "./pages/SettingsPage";
import { Wizard } from "./pages/Wizard";
import { putPicture } from "./pictures";
import { examRuns, hideNotice, showRoom, useNotices, useStore } from "./store";
import { nearDay } from "./text";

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
    <Strip
      lead={t("wizard.former_title")}
      action={
        <>
          <Button small onClick={() => act(() => api.permitRevoke(permit))}>{t("wizard.former_yes")}</Button>
          <Button small kind="secondary" onClick={() => act(api.formerKeep)}>
            {t("wizard.former_no")}
          </Button>
        </>
      }
    >
      {t("wizard.former_text")}
    </Strip>
  );
}

const ASKS_MS = 5_000;
const PERMIT_WARN_MS = 30 * 86_400_000;

function Main() {
  const { status, page, pins, adminUnlocked, selectedRoom, entering, openPage } = useStore();
  const openAdmin = () => openPage("admin");
  const [now] = useState(Date.now);
  // Only the key of the organization can answer the students.
  const owner = status?.access === "owner";
  useEffect(() => {
    if (!owner) return;
    const look = () =>
      void api.installsCount().then(
        (installAsks) => useStore.setState({ installAsks }),
        () => undefined,
      );
    look();
    const timer = setInterval(look, ASKS_MS);
    return () => clearInterval(timer);
  }, [owner]);
  const until = status?.permit_until_ms ?? null;
  // The others have a way back of their own.
  const inRoom = !entering && page !== "admin" && page !== "history" && page !== "settings";
  const button = (text: string, onClick: () => void) => (
    <Button small kind="secondary" onClick={onClick}>
      {text}
    </Button>
  );
  return (
    <div className="flex h-full flex-col">
      {!entering && (
        <>
          <Topbar />
          {/* They have a way back of their own. */}
          {page !== "history" && page !== "settings" && <Band />}
        </>
      )}
      {inRoom && <RoomStrips />}
      {status?.db_damaged === true && (
        <Strip tone="red" lead={t("error.db_damaged")}>
          {t("error.db_damaged_text")}
        </Strip>
      )}
      {status?.backup_stale === true && (
        <Strip role="status" lead={t("backup.stale")} action={button(t("backup.export"), openAdmin)}>
          {t("backup.stale_text")}
        </Strip>
      )}
      {status?.revocations_stale === true && (
        <Strip icon="key" lead={t("revocations.stale")} action={button(t("revocations.reissue"), reissueRevocations)}>
          {t("revocations.stale_text")}
        </Strip>
      )}
      {status?.former_permit && <Former permit={status.former_permit} />}
      {status?.key_lost === true && (
        <Strip
          tone="red"
          icon="key"
          lead={t("permit.key_lost")}
          action={status.access === "owner" ? button(t("admin.unlock"), openAdmin) : button(t("wizard.ask_save"), askAgain)}
        >
          {t(status.access === "owner" ? "permit.key_lost_owner" : "permit.key_lost_text")}
        </Strip>
      )}
      {status?.unknown_room === true && (
        <Strip icon="room" lead={t("permit.unknown_room")}>
          {t("permit.unknown_room_text")}
        </Strip>
      )}
      {until !== null && until - now < PERMIT_WARN_MS && (
        <Strip
          tone={until < now ? "red" : "yellow"}
          icon="key"
          lead={until < now ? t("permit.ended") : t("permit.ends", { date: nearDay(until) })}
          action={page !== "settings" && button(t("settings.title"), () => openPage("settings"))}
        >
          {t(until < now ? "permit.ended_text" : "permit.ends_text")}
        </Strip>
      )}
      {page === "admin" ? (
        adminUnlocked ? (
          <AdminPage />
        ) : pins ? (
          <main className={PAGE}>
            <PinsPage cards={pins} />
          </main>
        ) : (
          <PasswordPage />
        )
      ) : page === "history" ? (
        <HistoryPage />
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
  const { status, unlocking, closeAsked, rooms, selectedRoom, run, refresh } = useStore();
  const exam = useStore((s) => s.snapshot?.exam);
  const lesson = useStore((s) => s.snapshot?.lesson);
  const examOn = exam && exam.ended_ms === null;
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
          // The PINs are nowhere else.
          page: s.page === "admin" && !s.pins ? "room" : s.page,
        })),
      ),
      api.onRevocationsStale((stale) =>
        useStore.setState((s) => ({ status: s.status && { ...s.status, revocations_stale: stale } })),
      ),
      api.onDbDamaged(() => useStore.setState((s) => ({ status: s.status && { ...s.status, db_damaged: true } }))),
      api.onTakenOver((name) => useStore.setState({ takenBy: name })),
      api.onCloseAsked(() => {
        // The lesson ends with the application.
        const now = useStore.getState().snapshot;
        if (examRuns(now) || now?.lesson?.mine) useStore.setState({ closeAsked: true });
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
      {closeAsked && !examOn && lesson?.mine && (
        <ConfirmModal
          title={t("lesson.close_ask")}
          action={t("lesson.close_do")}
          stay={t("room.stay_here")}
          onConfirm={() => {
            useStore.setState({ closeAsked: false });
            void run(api.appQuit);
          }}
          onClose={() => useStore.setState({ closeAsked: false })}
        >
          <p>{t("lesson.close_text", { room: rooms.find((r) => r.room_id === selectedRoom)?.name ?? "" })}</p>
        </ConfirmModal>
      )}
      {closeAsked && examOn && (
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
      <Toasts items={notices} onDone={hideNotice} />
    </>
  );
}
