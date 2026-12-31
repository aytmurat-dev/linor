import { Icon, SelectField, t, type IconName } from "@linor/ui-kit";
import { useState, type ReactNode } from "react";
import { useStore } from "../store";

/** From a page that is about no room to the room, or to the list of the rooms. */
export function BackArrow({ text, onClick }: { text?: string; onClick?: () => void }) {
  const { selectedRoom, openPage } = useStore();
  const label = text ?? t(selectedRoom === null ? "room.choose" : "nav.to_room");
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={onClick ?? (() => openPage("room"))}
      className="-ml-2 flex size-11 shrink-0 items-center justify-center rounded-md transition-colors hover:bg-sunk"
    >
      <Icon name="back" className="size-6.5" />
    </button>
  );
}

/** The name of a page, one sentence about it, and at the right what is done with all of it. */
export function PageHead({ title, help, children }: { title: string; help?: string; children?: ReactNode }) {
  return (
    <header className="mb-7 flex flex-wrap items-end gap-x-5 gap-y-3">
      <div className="min-w-0 flex-1 basis-80">
        <h1 className="text-[2rem] leading-tight font-extrabold tracking-tight">{title}</h1>
        {help !== undefined && <p className="mt-1.5 max-w-prose text-muted">{help}</p>}
      </div>
      {children}
    </header>
  );
}

/** The place of a page under the top bar. */
export const PAGE = "min-h-0 min-w-0 flex-1 overflow-y-auto bg-white px-8 pt-8 pb-10 max-lg:px-4 max-lg:pt-5";

/** A section of the room: the class at the left, what is decided about it at the right. */
export function Split({ title, choice, side, dark = false, sideLabel, children }: {
  /** Not there while the page speaks for itself. */
  title?: string;
  /** Beside the title. */
  choice?: ReactNode;
  side: ReactNode;
  dark?: boolean;
  sideLabel: string;
  children: ReactNode;
}) {
  return (
    <main className="min-h-0 flex-1 overflow-y-auto bg-white">
      <div className="flex min-h-full flex-wrap">
        <div className="min-w-0 grow-999 basis-145 px-7.5 pt-7 pb-8 max-lg:px-4 max-lg:pt-5">
          {title !== undefined && (
            <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
              <h1 className="text-[2rem] leading-tight font-extrabold tracking-tight">{title}</h1>
              <div className="ml-auto max-lg:ml-0">{choice}</div>
            </div>
          )}
          {children}
        </div>
        <aside
          aria-label={sideLabel}
          className={`flex grow basis-84 flex-col gap-7 px-7 pt-7 pb-8 max-lg:px-4 ${dark ? "dark bg-ink text-white" : "bg-ground"}`}
        >
          {side}
        </aside>
      </div>
    </main>
  );
}

/** Nothing is here yet: what it will be, and how to begin. */
export function Empty({ icon, title, text, children }: {
  icon: IconName;
  title: string;
  text: string;
  children?: ReactNode;
}) {
  return (
    <section className="max-w-md rounded-lg bg-ground px-7 py-7">
      <Icon name={icon} className="size-8" />
      <h2 className="mt-2.5 text-[1.375rem] leading-tight font-extrabold">{title}</h2>
      <p className="mt-2.5">{text}</p>
      {children !== undefined && <div className="mt-4.5 flex flex-wrap gap-2">{children}</div>}
    </section>
  );
}

/** Sections that are about one room begin with the room that is open. */
export function useRoomChoice() {
  const { rooms, selectedRoom } = useStore();
  const [chosen, setRoomId] = useState(selectedRoom);
  const room = rooms.find((r) => r.room_id === chosen) ?? rooms[0];
  return { rooms, room, setRoomId };
}

/** `note`: what is said about a room beside its name. */
export function RoomSelect({ value, onChange, note }: {
  value: string;
  onChange: (roomId: string) => void;
  note?: (roomId: string) => string;
}) {
  const rooms = useStore((s) => s.rooms);
  return (
    <SelectField
      className="w-52"
      label={t("policy.room")}
      value={value}
      onChange={onChange}
      options={rooms.map((r) => ({ value: r.room_id, text: r.name + (note?.(r.room_id) ?? "") }))}
    />
  );
}
