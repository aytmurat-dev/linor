import { Licenses, Modal, t } from "@linor/ui-kit";
import { useState, type ReactNode } from "react";
import { useStore } from "../store";
import { SettingsModal } from "./SettingsModal";

function Item({ current, onClick, children }: {
  current: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-current={current ? "page" : undefined}
      onClick={onClick}
      className="w-full truncate rounded-md px-3 py-2 text-left hover:bg-ground aria-[current=page]:bg-accent aria-[current=page]:font-medium aria-[current=page]:text-white"
    >
      {children}
    </button>
  );
}

export function Sidebar() {
  const { status, rooms, selectedRoom, page, run, selectRoom, openAdmin, openJournal, openReports } = useStore();
  const [settings, setSettings] = useState(false);
  const [about, setAbout] = useState(false);
  const version = t("about.version", { version: status?.version ?? "" });
  return (
    <nav className="flex w-60 shrink-0 max-lg:w-44 flex-col border-r border-line bg-white p-3">
      <p className="truncate px-3 pt-1 pb-4 text-base font-semibold" title={status?.org_name ?? ""}>
        {status?.org_name}
      </p>
      <h2 className="px-3 pb-1 text-xs text-muted">{t("rooms.title")}</h2>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {rooms.map((room) => (
          <Item
            key={room.room_id}
            current={page === "room" && room.room_id === selectedRoom}
            onClick={() => void run(() => selectRoom(room.room_id))}
          >
            {room.name}
          </Item>
        ))}
      </div>
      <div className="border-t border-line pt-2">
        <Item current={page === "journal"} onClick={openJournal}>
          {t("journal.title")}
        </Item>
        <Item current={page === "reports"} onClick={openReports}>
          {t("report.title")}
        </Item>
        {status?.access !== "none" && (
          <Item current={page === "admin"} onClick={openAdmin}>
            {t("admin.title")}
          </Item>
        )}
        <Item current={false} onClick={() => setSettings(true)}>
          {t("settings.title")}
        </Item>
        <button
          type="button"
          title={t("about.title")}
          onClick={() => setAbout(true)}
          className="px-3 pt-2 text-xs text-muted hover:underline"
        >
          {version}
        </button>
      </div>
      {about && (
        <Modal title={t("about.title")} onClose={() => setAbout(false)}>
          <p>Linor Teacher. {version}</p>
          {status?.contact && (
            <p className="mt-2 select-text">{t("about.contact", { contact: status.contact })}</p>
          )}
          <Licenses load={() => import("../../../../THIRD_PARTY.md?raw")} />
        </Modal>
      )}
      {settings && <SettingsModal onClose={() => setSettings(false)} />}
    </nav>
  );
}
