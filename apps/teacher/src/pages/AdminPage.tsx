import { Button, Card, t } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { BackupButton } from "../components/BackupButton";
import { flushDraft } from "../draft";
import { useStore } from "../store";
import { PcsTab } from "./PcsTab";
import { PolicyTab } from "./PolicyTab";
import { RoomsTab } from "./RoomsTab";
import { UpdateTab } from "./UpdateTab";

const TABS = ["rooms", "pcs", "policy", "update", "backup"] as const;

function BackupTab() {
  const stale = useStore((s) => s.status?.backup_stale === true);
  return (
    <Card className="max-w-2xl">
      <p className="mb-3">{t("backup.help")}</p>
      <p className={`mb-4 ${stale ? "text-warn" : "text-ok"}`}>
        {stale ? t("backup.stale") : t("backup.fresh")}
      </p>
      <BackupButton />
    </Card>
  );
}

export function AdminPage() {
  const run = useStore((s) => s.run);
  const [tab, setTab] = useState<(typeof TABS)[number]>("rooms");
  const lock = () =>
    run(async () => {
      await flushDraft();
      await api.adminLock();
      useStore.setState({ adminUnlocked: false, page: "room" });
    });
  return (
    <main className="flex min-w-0 flex-1 flex-col">
      <header className="flex items-end gap-6 border-b border-line bg-white px-6 pt-3">
        <h1 className="pb-3 text-xl font-semibold">{t("admin.title")}</h1>
        <div role="tablist" className="flex gap-1">
          {TABS.map((name) => (
            <button
              key={name}
              type="button"
              role="tab"
              aria-selected={tab === name}
              onClick={() => setTab(name)}
              className="border-b-2 border-transparent px-3 pb-3 text-muted hover:text-ink aria-selected:border-accent aria-selected:font-medium aria-selected:text-ink"
            >
              {t(`admin.tab_${name}`)}
            </button>
          ))}
        </div>
        <Button kind="secondary" className="mb-2 ml-auto" onClick={() => void lock()}>
          {t("admin.lock")}
        </Button>
      </header>
      <div role="tabpanel" className="min-h-0 flex-1 overflow-y-auto p-6">
        {tab === "rooms" && <RoomsTab />}
        {tab === "pcs" && <PcsTab />}
        {tab === "policy" && <PolicyTab />}
        {tab === "update" && <UpdateTab />}
        {tab === "backup" && <BackupTab />}
      </div>
    </main>
  );
}
