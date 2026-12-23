import { t, Toast } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "./api";
import { ConfirmModal } from "./components/ConfirmModal";
import { PasswordModal } from "./components/PasswordModal";
import { Sidebar } from "./components/Sidebar";
import { AdminPage } from "./pages/AdminPage";
import { JournalPage } from "./pages/JournalPage";
import { ReportsPage } from "./pages/ReportsPage";
import { RoomPage } from "./pages/RoomPage";
import { Wizard } from "./pages/Wizard";
import { putPicture } from "./pictures";
import { useStore } from "./store";

function Main() {
  const { status, page, adminUnlocked, selectedRoom, openAdmin } = useStore();
  return (
    <div className="flex h-full flex-col">
      {status?.backup_stale === true && (
        <button
          type="button"
          onClick={openAdmin}
          className="border-b border-line bg-warn/10 px-6 py-2 text-left text-warn hover:underline"
        >
          {t("backup.stale")}
        </button>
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
  const { status, unlocking, closeAsked, notice, run, refresh } = useStore();
  // The wizard goes on after the organization is created.
  const [wizard, setWizard] = useState(false);
  const hideNotice = useCallback(() => useStore.setState({ notice: null }), []);

  useEffect(() => {
    const stops = [
      api.onRoomState((snapshot) => useStore.setState({ snapshot })),
      api.onAdminLocked(() => 
        useStore.setState((s) => ({
          adminUnlocked: false,
          page: s.page === "admin" ? "room" : s.page,
        })),
      ),
      api.onCloseAsked(() => useStore.setState({ closeAsked: true })),
    ];
    void run(() => api.thumbsOpen(putPicture));
    void run(async () => {
      await refresh();
      setWizard(useStore.getState().status?.configured === false);
    });
    return () => stops.forEach((stop) => void stop.then((f) => f()));
  }, [run, refresh]);

  const finishWizard = () =>
    run(async () => {
      // Whoever sits here later must know the password.
      await api.adminLock();
      await refresh();
      setWizard(false);
    });

  return (
    <>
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
      {closeAsked && (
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
      {notice && <Toast key={notice.id} text={notice.text} kind={notice.kind} onDone={hideNotice} />}
    </>
  );
}
