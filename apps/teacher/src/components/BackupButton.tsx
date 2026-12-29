import { Button, t } from "@linor/ui-kit";
import * as api from "../api";
import { useStore } from "../store";

export function BackupButton({ onSaved }: { onSaved?: () => void }) {
  const { run, notify, refresh } = useStore();
  const save = () =>
    run(async () => {
      const path = await api.chooseBackupTarget();
      if (path === null) return;
      await api.backupExport(path);
      notify(t("backup.saved"));
      onSaved?.();
      await refresh();
    });
  return <Button icon="usb" onClick={() => void save()}>{t("backup.export")}</Button>;
}
