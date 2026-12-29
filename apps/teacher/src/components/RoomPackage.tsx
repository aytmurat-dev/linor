import { Button, t } from "@linor/ui-kit";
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

export function OrgCode() {
  const code = useStore().status?.org_code;
  return code ? <p className="mt-6 max-w-prose rounded-lg bg-ground px-5 py-4 select-text">{t("rooms.org_code", { code })}</p> : null;
}

export function RoomPackage({ roomId, name }: { roomId: string; name: string }) {
  const save = useRoomExport();
  return (
    <>
      <Button icon="usb" onClick={() => void save(roomId, name)}>{t("rooms.save_package")}</Button>
      <p className="mt-4 whitespace-pre-line select-text">
        {t("wizard.install_help", { file: api.packageName(name) })}
      </p>
      <OrgCode />
    </>
  );
}
