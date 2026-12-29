import { Button, Icon, Mark, Screens, t } from "@linor/ui-kit";
import { useStore } from "../store";

/** The rooms of the teacher. The one that is opened belongs to the teacher when it is free. */
export function RoomChooser() {
  const { status, rooms, run, selectRoom, openPage } = useStore();
  const admin = status !== null && status.access !== "none";
  return (
    <div className="flex min-h-0 flex-1 bg-white">
      <div aria-hidden className="w-[27%] shrink-0 overflow-hidden max-lg:w-48">
        <Screens tone="blue" />
      </div>
      <main className="min-w-0 flex-1 overflow-y-auto px-14 py-9 max-lg:px-6">
        <div className="mb-12 flex flex-wrap items-center gap-3 max-lg:mb-8">
          <Mark className="size-7" />
          <span className="text-[1.375rem] font-extrabold">Linor</span>
          <span className="truncate text-muted">{status?.org_name}</span>
          <div className="ml-auto flex gap-1">
            {admin && (
              <Button kind="bare" small icon="admin" onClick={() => openPage("admin")}>
                {t("admin.title")}
              </Button>
            )}
            <Button kind="bare" small icon="settings" onClick={() => openPage("settings")}>
              {t("settings.title")}
            </Button>
          </div>
        </div>
        <h1 className="text-[2.5rem] leading-tight font-extrabold tracking-tight">
          {t(rooms.length === 0 ? "room.no_rooms_title" : "room.choose")}
        </h1>
        <p className="mt-2 mb-8 max-w-prose text-lg text-muted">{t(rooms.length === 0 ? "room.no_rooms" : "room.none")}</p>
        {rooms.length === 0 && admin && (
          <Button icon="plus" onClick={() => openPage("admin")}>
            {t("rooms.create")}
          </Button>
        )}
        <ul>
          {rooms.map((room) => (
            <li key={room.room_id} className="border-t border-line">
              <button
                type="button"
                onClick={() => void run(() => selectRoom(room.room_id))}
                className="group -mx-5 flex min-h-26 w-[calc(100%+2.5rem)] items-center gap-7 px-5 py-4 text-left hover:bg-ground"
              >
                <span className="min-w-0 flex-1 font-tall text-5xl leading-none font-extrabold break-words">{room.name}</span>
                <span className="shrink-0 text-muted">{t("rooms.pcs", { count: room.active })}</span>
                <span className="flex shrink-0 items-center gap-2 font-bold">
                  {t("room.enter")}
                  <Icon name="go" className="size-5 transition-transform group-hover:translate-x-1" />
                </span>
              </button>
            </li>
          ))}
        </ul>
      </main>
    </div>
  );
}
