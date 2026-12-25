import { Button, Card, t } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { BackupButton } from "../components/BackupButton";
import { ChangePasswordModal } from "../components/ChangePasswordModal";
import { OrgKeyCard } from "../components/OrgKeyCard";
import { flushDraft } from "../draft";
import { useStore } from "../store";
import { AuditTab } from "./AuditTab";
import { FreezeTab } from "./FreezeTab";
import { InternetTab } from "./InternetTab";
import { PcsTab } from "./PcsTab";
import { PolicyTab } from "./PolicyTab";
import { RoomsTab } from "./RoomsTab";
import { StudentsTab } from "./StudentsTab";
import { TeachersTab } from "./TeachersTab";
import { UpdateTab } from "./UpdateTab";

const TABS = ["rooms", "pcs", "policy", "freeze", "internet", "students", "teachers", "update", "backup", "audit"] as const;
type Tab = (typeof TABS)[number];
/** Without the organization key (8.1.6). */
const DEPUTY: readonly Tab[] = ["pcs", "policy", "freeze", "update", "audit"];

function BackupTab() {
  const stale = useStore((s) => s.status?.backup_stale === true);
  return (
    <>
      <Card className="max-w-2xl">
        <p className="mb-3">{t("backup.help")}</p>
        <p className={`mb-4 ${stale ? "text-warn" : "text-ok"}`}>
          {stale ? t("backup.stale") : t("backup.fresh")}
        </p>
        <BackupButton />
      </Card>
      <OrgKeyCard />
    </>
  );
}

export function AdminPage() {
  const run = useStore((s) => s.run);
  const deputy = useStore((s) => s.status?.access === "deputy");
  const tabs = deputy ? DEPUTY : TABS;
  const [tab, setTab] = useState<Tab>(deputy ? "pcs" : "rooms");
  const [changing, setChanging] = useState(false);
  const lock = () =>
    run(async () => {
      try {
        await flushDraft();
      } finally {
        await api.adminLock();
        useStore.setState({ adminUnlocked: false, page: "room" });
      }
    });
  return (
    <main className="flex min-w-0 flex-1 flex-col">
      <header className="flex flex-wrap items-end gap-x-6 border-b border-line bg-white px-6 pt-3">
        <h1 className="pb-3 text-xl font-semibold">{t("admin.title")}</h1>
        <div role="tablist" className="order-last flex w-full flex-wrap gap-1 xl:order-none xl:w-auto">
          {tabs.map((name) => (
            <button
              key={name}
              type="button"
              role="tab"
              aria-selected={tab === name}
              onClick={() => setTab(name)}
              className="border-b-2 border-transparent px-3 pb-3 whitespace-nowrap max-lg:px-2 max-lg:pb-1 text-muted hover:text-ink aria-selected:border-accent aria-selected:font-medium aria-selected:text-ink"
            >
              {t(`admin.tab_${name}`)}
            </button>
          ))}
        </div>
        <Button kind="secondary" className="mb-2 ml-auto whitespace-nowrap" onClick={() => setChanging(true)}>
          {t("admin.change_password")}
        </Button>
        <Button kind="secondary" className="mb-2 -ml-3 whitespace-nowrap" onClick={() => void lock()}>
          {t("admin.lock")}
        </Button>
        {changing && <ChangePasswordModal onClose={() => setChanging(false)} />}
      </header>
      <div role="tabpanel" className="min-h-0 flex-1 overflow-y-auto p-6">
        {tab === "rooms" && <RoomsTab />}
        {tab === "pcs" && <PcsTab />}
        {tab === "policy" && <PolicyTab />}
        {tab === "freeze" && <FreezeTab />}
        {tab === "internet" && <InternetTab />}
        {tab === "students" && <StudentsTab />}
        {tab === "teachers" && <TeachersTab />}
        {tab === "update" && <UpdateTab />}
        {tab === "backup" && <BackupTab />}
        {tab === "audit" && <AuditTab />}
      </div>
    </main>
  );
}
