import { Button, Desks, IconButton, Modal, t } from "@linor/ui-kit";
import { useEffect, useId, useRef, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { ConfirmModal } from "../components/ConfirmModal";
import { NameModal } from "../components/NameModal";
import { Empty, PageHead } from "../components/PageHead";
import { OrgCode, PackageModal } from "../components/RoomPackage";
import { useStore } from "../store";

type Dialog = { kind: "rename" | "delete" | "busy" | "export"; room: api.Room };

/** Which classes learn in the room: its computers get no other students. */
function Classes({ room, onSave, onClose }: {
  room: api.Room;
  onSave: (classes: string[]) => void;
  onClose: () => void;
}) {
  const run = useStore((s) => s.run);
  const id = useId();
  const [all, setAll] = useState<string[]>();
  const [chosen, setChosen] = useState(room.classes);
  useEffect(() => {
    void run(async () => {
      const students = (await api.studentsList()).filter((s) => s.active);
      // A class without students stays visible, so that it can be taken away.
      const names = new Set([...students.map((s) => s.class), ...room.classes]);
      setAll([...names].sort((a, b) => a.localeCompare(b, undefined, { numeric: true })));
    });
  }, [run, room]);
  return (
    <section aria-labelledby={id} className="mb-4 w-full animate-in rounded-lg bg-ground px-5.5 py-5">
      <h2 id={id} className="text-xl leading-tight font-extrabold">
        {t("rooms.classes_title", { name: room.name })}
      </h2>
      {all?.length === 0 && <p className="mt-3 text-muted">{t("rooms.classes_none")}</p>}
      <div className="my-4 flex flex-wrap gap-x-6 gap-y-2.5">
        {all?.map((name) => (
          <Check
            key={name}
            label={name}
            on={chosen.includes(name)}
            onChange={(on) => setChosen(on ? [...chosen, name] : chosen.filter((c) => c !== name))}
          />
        ))}
      </div>
      <p className="max-w-prose text-muted">{t("rooms.classes_note")}</p>
      <div className="mt-4 flex gap-2">
        <Button small disabled={!all} onClick={() => onSave(chosen)}>
          {t("common.save")}
        </Button>
        <Button small kind="secondary" onClick={onClose}>
          {t("common.cancel")}
        </Button>
      </div>
    </section>
  );
}

export function RoomsTab() {
  const { rooms, run, refresh } = useStore();
  const [dialog, setDialog] = useState<Dialog>();
  /** The room whose classes are being chosen. */
  const [open, setOpen] = useState<string>();
  const [name, setName] = useState("");
  const field = useRef<HTMLInputElement>(null);
  const close = () => setDialog(undefined);
  const change = (action: () => Promise<unknown>) => {
    close();
    return run(async () => {
      await action();
      await refresh();
    });
  };
  const create = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (name.trim() !== "" && (await change(() => api.roomCreate(name.trim())))) setName("");
  };
  return (
    <>
      <PageHead title={t("admin.tab_rooms")}>
        <form onSubmit={(e) => void create(e)} className="flex gap-2">
          <input
            ref={field}
            aria-label={t("rooms.new_name")}
            placeholder={`Informatika-${rooms.length + 1}`}
            value={name}
            maxLength={40}
            onChange={(e) => setName(e.target.value)}
            className="h-11 w-55 rounded-md border-[1.5px] border-field bg-white px-3"
          />
          <Button type="submit" icon="plus" disabled={name.trim() === ""}>
            {t("rooms.create")}
          </Button>
        </form>
      </PageHead>
      {rooms.length === 0 ? (
        <Empty icon="room" title={t("rooms.empty_title")} text={t("rooms.empty_text")}>
          <Button icon="plus" onClick={() => field.current?.focus()}>
            {t("rooms.create")}
          </Button>
        </Empty>
      ) : (
        <ul className="border-t border-line">
          {rooms.map((room) => (
            <li key={room.room_id} className="flex min-h-21 flex-wrap items-center gap-x-6 border-b border-line">
              <span className="min-w-0 flex-1 basis-60 truncate py-4 font-tall text-4xl leading-none font-extrabold">{room.name}</span>
              <span className="w-34 text-sm text-muted">
                {room.active > 0 && (
                  <span aria-hidden className="mb-1.5 block text-ink">
                    <Desks on={Array<boolean>(room.active).fill(true)} columns={6} label="" />
                  </span>
                )}
                {t("rooms.pcs", { count: room.active })}
              </span>
              <span className={`w-60 break-words max-lg:w-32 ${room.classes.length === 0 ? "text-muted" : ""}`}>
                {room.classes.join(", ") || t("rooms.classes_all")}
              </span>
              <span className="flex items-center gap-1.5 py-3">
                <Button kind="secondary" small icon="usb" onClick={() => setDialog({ kind: "export", room })}>
                  {t("rooms.export")}
                </Button>
                <Button
                  kind="secondary"
                  small
                  aria-expanded={open === room.room_id}
                  onClick={() => setOpen(open === room.room_id ? undefined : room.room_id)}
                >
                  {t("rooms.classes")}
                </Button>
                <IconButton icon="edit" label={`${room.name}: ${t("rooms.rename")}`} onClick={() => setDialog({ kind: "rename", room })} />
                <IconButton
                  icon="trash"
                  label={`${room.name}: ${t("rooms.delete")}`}
                  onClick={() => setDialog({ kind: room.active > 0 ? "busy" : "delete", room })}
                />
              </span>
              {open === room.room_id && (
                <Classes
                  room={room}
                  onSave={(classes) => {
                    setOpen(undefined);
                    void change(() => api.roomClasses(room.room_id, classes));
                  }}
                  onClose={() => setOpen(undefined)}
                />
              )}
            </li>
          ))}
        </ul>
      )}
      <OrgCode className="mt-8" />
      {dialog?.kind === "rename" && (
        <NameModal
          title={t("rooms.rename_title")}
          label={t("rooms.name")}
          initial={dialog.room.name}
          max={40}
          onSave={(next) => void change(() => api.roomRename(dialog.room.room_id, next))}
          onClose={close}
        />
      )}
      {dialog?.kind === "delete" && (
        <ConfirmModal
          title={t("rooms.delete_title", { name: dialog.room.name })}
          action={t("rooms.delete")}
          danger
          onConfirm={() => void change(() => api.roomDelete(dialog.room.room_id))}
          onClose={close}
        >
          <p>{t("rooms.delete_text")}</p>
        </ConfirmModal>
      )}
      {dialog?.kind === "busy" && (
        <Modal
          title={t("rooms.busy_title")}
          onClose={close}
          footer={
            <Button kind="secondary" onClick={close}>
              {t("common.close")}
            </Button>
          }
        >
          <p>{t("rooms.busy_text", { name: dialog.room.name, count: dialog.room.active })}</p>
        </Modal>
      )}
      {dialog?.kind === "export" && <PackageModal room={dialog.room} onClose={close} />}
    </>
  );
}
