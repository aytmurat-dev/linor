import { Button, Icon, t } from "@linor/ui-kit";
import { useEffect } from "react";
import * as api from "../api";
import { Arrow, EntryPage, TITLE } from "../components/EntryPage";
import { Tiles } from "../components/Tiles";
import { SideButtons } from "../components/Topbar";
import { useStore } from "../store";

/** The computers answer every five seconds. */
const LOOK_MS = 2_000;

function RoomRow({ room, onOpen }: { room: api.Room; onOpen: () => void }) {
  const { active, online, busy } = room;
  const known = active > 0 && online !== null;
  return (
    <button
      type="button"
      onClick={onOpen}
      className="group -mx-6 flex min-h-29 w-[calc(100%+3rem)] flex-wrap items-center gap-x-8 gap-y-3.5 px-6 py-4.5 text-left transition-colors hover:bg-link hover:text-white"
    >
      <span
        className={`min-w-0 flex-1 basis-56 font-tall text-[3.125rem] leading-[0.95] font-extrabold break-words ${busy ? "text-muted group-hover:text-white" : ""}`}
      >
        {room.name}
      </span>
      {known && (
        <>
          <Tiles on={online} count={active} />
          <span title={t("room.on")} className="flex w-32 shrink-0 items-center gap-2 text-xl font-bold tabular-nums">
            <Icon name="power" />
            <span className="sr-only">{t("room.on")}</span>
            {online} / {active}
          </span>
        </>
      )}
      <span
        className={`w-40 shrink-0 text-lg leading-tight font-bold group-hover:text-white ${known && !busy ? "text-green" : "text-muted"}`}
      >
        {busy ? t("room.taken") : known ? t("room.free") : t("rooms.pcs", { count: active })}
        {(busy || online === 0) && known && (
          <span className="block truncate text-base font-normal text-muted group-hover:text-white">{busy ?? t("room.all_off")}</span>
        )}
      </span>
      <Arrow label={t(busy ? "room.look" : "room.enter")} />
    </button>
  );
}

/** The rooms of the teacher. The one that is opened belongs to the teacher when it is free. */
export function RoomChooser() {
  const { status, rooms, run, selectRoom, openPage } = useStore();
  const admin = status !== null && status.access !== "none";
  const none = rooms.length === 0;
  useEffect(() => {
    // The next look repeats what failed.
    const look = () => void api.roomList().then((now) => useStore.setState({ rooms: now }), () => undefined);
    look();
    const timer = setInterval(look, LOOK_MS);
    return () => clearInterval(timer);
  }, []);
  return (
    <EntryPage
      scene={none ? "empty" : "room"}
      about={<span className="truncate text-muted">{status?.org_name}</span>}
      side={<SideButtons large />}
    >
      <h1 className={TITLE}>{t(none ? "room.no_rooms_title" : "room.choose")}</h1>
      <p className="mt-2 mb-7.5 max-w-prose text-lg text-muted">
        {t(!none ? "room.none" : admin ? "room.no_rooms_admin" : "room.no_rooms")}
      </p>
      {none && admin && (
        <Button icon="plus" className="min-h-13.5! px-5.5! text-lg" onClick={() => openPage("admin")}>
          {t("rooms.create")}
        </Button>
      )}
      <ul>
        {rooms.map((room) => (
          <li key={room.room_id} className="border-t border-line">
            <RoomRow room={room} onOpen={() => void run(() => selectRoom(room.room_id))} />
          </li>
        ))}
      </ul>
    </EntryPage>
  );
}
