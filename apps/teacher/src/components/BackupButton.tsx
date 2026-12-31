import { Button, t } from "@linor/ui-kit";
import * as api from "../api";
import { useStore } from "../store";

export function BackupButton({ again = false, onSaved }: { again?: boolean; onSaved?: () => void }) {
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
  return (
    <Button kind={again ? "secondary" : "primary"} icon="usb" onClick={() => void save()}>
      {t(again ? "backup.again" : "backup.export")}
    </Button>
  );
}
