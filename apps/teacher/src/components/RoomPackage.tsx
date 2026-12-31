import { Button, Icon, Modal, t } from "@linor/ui-kit";
import * as api from "../api";
import { useStore } from "../store";

/** Saves the package of a room. `onSaved` runs only when a file was written. */
export function useRoomExport(onSaved?: () => void) {
  const { run, notify } = useStore();
  return (roomId: string, name: string) =>
    run(async () => {
      const path = await api.chooseRoomTarget(name);
      if (path === null) return;
      await api.roomExport(roomId, path);
      notify(t("rooms.exported"));
      onSaved?.();
    });
}

export function OrgCode({ className = "" }: { className?: string }) {
  const code = useStore().status?.org_code;
  if (!code) return null;
  return (
    <section className={`flex flex-wrap items-center gap-x-7 gap-y-3 rounded-lg bg-ground px-5.5 py-5 ${className}`}>
      <div className="min-w-0 flex-1 basis-60">
        <h2 className="text-xl leading-tight font-extrabold">{t("rooms.org_code")}</h2>
        <p className="mt-1">{t("rooms.org_code_text")}</p>
      </div>
      <strong className="font-mono text-3xl tracking-wide select-text">{code}</strong>
    </section>
  );
}

/** What goes to the computers of a room on a flash drive. */
export function PackageModal({ room, onClose }: { room: api.Room; onClose: () => void }) {
  const save = useRoomExport(onClose);
  return (
    <Modal
      title={t("rooms.export")}
      onClose={onClose}
      footer={
        <>
          <Button icon="usb" onClick={() => void save(room.room_id, room.name)}>
            {t("rooms.save_package")}
          </Button>
          <Button kind="secondary" onClick={onClose}>
            {t("common.close")}
          </Button>
        </>
      }
    >
      <p>{t("rooms.package_text")}</p>
      <ul className="mt-3 space-y-1.5 font-mono text-[0.9375rem]">
        {[api.packageName(room.name), "linor-student-setup.exe"].map((file) => (
          <li key={file} className="flex items-center gap-2.5 rounded-md bg-ground px-3 py-2.5 select-text">
            <Icon name="file" /> {file}
          </li>
        ))}
      </ul>
    </Modal>
  );
}
