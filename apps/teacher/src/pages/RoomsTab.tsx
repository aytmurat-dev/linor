import { Button, Desks, IconButton, Modal, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { ConfirmModal } from "../components/ConfirmModal";
import { NameModal } from "../components/NameModal";
import { PageHead } from "../components/PageHead";
import { OrgCode, RoomPackage } from "../components/RoomPackage";
import { useStore } from "../store";

type Dialog =
  | { kind: "create" }
  | { kind: "rename" | "classes" | "delete" | "export"; room: api.Room };

/** Which classes learn in the room: its computers get no other students. */
function ClassesModal({ room, onSave, onClose }: {
  room: api.Room;
  onSave: (classes: string[]) => void;
  onClose: () => void;
}) {
  const { run } = useStore();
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
    <ConfirmModal
      title={t("rooms.classes_title", { name: room.name })}
      action={t("common.save")}
      disabled={!all}
      onConfirm={() => onSave(chosen)}
      onClose={onClose}
    >
      <p className="mb-3">{t("rooms.classes_note")}</p>
      {all?.length === 0 && <p className="text-muted">{t("rooms.classes_none")}</p>}
      <div className="grid max-h-64 grid-cols-3 gap-2 overflow-y-auto">
        {all?.map((name) => (
          <Check
            key={name}
            label={name}
            on={chosen.includes(name)}
            onChange={(on) => setChosen(on ? [...chosen, name] : chosen.filter((c) => c !== name))}
          />
        ))}
      </div>
    </ConfirmModal>
  );
}

export function RoomsTab() {
  const { rooms, run, refresh } = useStore();
  const [dialog, setDialog] = useState<Dialog>();
  const close = () => setDialog(undefined);
  const change = (action: () => Promise<unknown>) => {
    close();
    void run(async () => {
      await action();
      await refresh();
    });
  };
  return (
    <>
      <PageHead title={t("admin.tab_rooms")}>
        <Button icon="plus" onClick={() => setDialog({ kind: "create" })}>
          {t("rooms.create")}
        </Button>
      </PageHead>
      <ul className="border-t border-line">
        {rooms.map((room) => (
          <li key={room.room_id} className="flex flex-wrap items-center gap-x-6 gap-y-3 border-b border-line py-4">
            <span className="min-w-0 flex-1 basis-60 truncate font-tall text-4xl leading-none font-extrabold">{room.name}</span>
            <span className="w-36 text-sm text-muted">
              {room.active > 0 && (
                <span aria-hidden className="mb-1.5 block text-ink">
                  <Desks on={Array<boolean>(room.active).fill(true)} columns={8} label="" className="h-2" />
                </span>
              )}
              {t("rooms.pcs", { count: room.active })}
            </span>
            <span className="flex items-center gap-1.5">
              <Button kind="secondary" small icon="usb" onClick={() => setDialog({ kind: "export", room })}>
                {t("rooms.export")}
              </Button>
              <Button kind="secondary" small onClick={() => setDialog({ kind: "classes", room })}>
                {room.classes.length > 0 ? t("rooms.classes_count", { count: room.classes.length }) : t("rooms.classes")}
              </Button>
              <IconButton icon="edit" label={t("rooms.rename")} onClick={() => setDialog({ kind: "rename", room })} />
              <IconButton
                icon="trash"
                label={t("rooms.delete")}
                disabled={room.active > 0}
                onClick={() => setDialog({ kind: "delete", room })}
              />
            </span>
          </li>
        ))}
      </ul>
      {rooms.length === 0 && <p className="mt-4 text-muted">{t("room.none")}</p>}
      <OrgCode />
      {dialog?.kind === "create" && (
        <NameModal
          title={t("rooms.create")}
          label={t("rooms.name")}
          max={40}
          onSave={(name) => change(() => api.roomCreate(name))}
          onClose={close}
        />
      )}
      {dialog?.kind === "rename" && (
        <NameModal
          title={t("rooms.rename")}
          label={t("rooms.name")}
          initial={dialog.room.name}
          max={40}
          onSave={(name) => change(() => api.roomRename(dialog.room.room_id, name))}
          onClose={close}
        />
      )}
      {dialog?.kind === "classes" && (
        <ClassesModal
          room={dialog.room}
          onSave={(classes) => change(() => api.roomClasses(dialog.room.room_id, classes))}
          onClose={close}
        />
      )}
      {dialog?.kind === "delete" && (
        <ConfirmModal
          title={t("rooms.delete")}
          action={t("rooms.delete")}
          danger
          onConfirm={() => change(() => api.roomDelete(dialog.room.room_id))}
          onClose={close}
        >
          <p>{t("rooms.delete_confirm", { name: dialog.room.name })}</p>
        </ConfirmModal>
      )}
      {dialog?.kind === "export" && (
        <Modal title={t("rooms.export")} onClose={close}>
          <RoomPackage roomId={dialog.room.room_id} name={dialog.room.name} />
        </Modal>
      )}
    </>
  );
}
