import { Button, Card, Modal, t } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { ConfirmModal } from "../components/ConfirmModal";
import { NameModal } from "../components/NameModal";
import { OrgCode, RoomPackage } from "../components/RoomPackage";
import { useStore } from "../store";

type Dialog =
  | { kind: "create" }
  | { kind: "rename" | "delete" | "export"; room: api.Room };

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
      <Button onClick={() => setDialog({ kind: "create" })}>{t("rooms.create")}</Button>
      <OrgCode />
      <Card className="mt-4 max-w-3xl">
        <ul className="divide-y divide-line">
          {rooms.map((room) => (
            <li key={room.room_id} className="flex items-center gap-2 py-2 first:pt-0 last:pb-0">
              <span className="min-w-0 flex-1 truncate font-medium">{room.name}</span>
              <span className="mr-3 text-muted">{t("rooms.pcs", { count: room.active })}</span>
              <Button kind="secondary" onClick={() => setDialog({ kind: "export", room })}>
                {t("rooms.export")}
              </Button>
              <Button kind="secondary" onClick={() => setDialog({ kind: "rename", room })}>
                {t("rooms.rename")}
              </Button>
              <Button
                kind="secondary"
                disabled={room.active > 0}
                onClick={() => setDialog({ kind: "delete", room })}
              >
                {t("rooms.delete")}
              </Button>
            </li>
          ))}
        </ul>
        {rooms.length === 0 && <p className="text-muted">{t("room.none")}</p>}
      </Card>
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
