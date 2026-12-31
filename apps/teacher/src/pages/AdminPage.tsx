import { Icon, t } from "@linor/ui-kit";
import { Fragment, useState } from "react";
import * as api from "../api";
import { ChangePasswordModal } from "../components/ChangePasswordModal";
import { PAGE } from "../components/PageHead";
import { flushDraft } from "../draft";
import { useStore } from "../store";
import { AuditTab } from "./AuditTab";
import { BackupTab } from "./BackupTab";
import { FreezeTab } from "./FreezeTab";
import { InternetTab } from "./InternetTab";
import { PcsTab } from "./PcsTab";
import { PinsPage } from "./PinsPage";
import { PolicyTab } from "./PolicyTab";
import { RoomsTab } from "./RoomsTab";
import { SoftTab } from "./SoftTab";
import { StudentsTab } from "./StudentsTab";
import { TeachersTab } from "./TeachersTab";
import { UpdateTab } from "./UpdateTab";

/** The sections of the menu, by what they are about. */
const GROUPS = [
  { name: "room", tabs: ["rooms", "pcs", "policy", "internet"] },
  { name: "people", tabs: ["students", "teachers"] },
  { name: "tech", tabs: ["freeze", "soft", "update"] },
  { name: "org", tabs: ["backup", "audit"] },
] as const;
const ICONS = {
  rooms: "room",
  pcs: "grid",
  policy: "shield",
  internet: "wifi",
  students: "person",
  teachers: "key",
  freeze: "snow",
  soft: "collect",
  update: "refresh",
  backup: "usb",
  audit: "log",
} as const;
type Tab = keyof typeof ICONS;
/** Without the organization key (8.1.6). */
const DEPUTY: readonly Tab[] = ["pcs", "policy", "freeze", "soft", "update", "audit"];

const NAV = "flex min-h-10 w-full items-center gap-3 rounded-md px-3 text-left font-semibold hover:bg-ink/8";

export function AdminPage() {
  const run = useStore((s) => s.run);
  const deputy = useStore((s) => s.status?.access === "deputy");
  const groups = GROUPS.map((g) => ({ ...g, tabs: g.tabs.filter((tab) => !deputy || DEPUTY.includes(tab)) })).filter(
    (g) => g.tabs.length > 0,
  );
  const pins = useStore((s) => s.pins);
  // Whoever comes because of the sign in the top bar looks for them.
  const asks = useStore((s) => s.installAsks);
  const [tab, setTab] = useState<Tab>(deputy ? "pcs" : asks > 0 ? "soft" : "rooms");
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
    <div className="flex min-h-0 flex-1">
      <aside className="flex w-58 shrink-0 flex-col gap-6 overflow-y-auto bg-ground px-3.5 py-6 max-lg:w-48">
        <div role="tablist" aria-label={t("admin.title")} aria-orientation="vertical" className="flex flex-col gap-0.5">
          {groups.map((group) => (
            <Fragment key={group.name}>
              <span role="presentation" className="px-3 pt-4 pb-1 text-xs text-muted first:pt-0">
                {t(`admin.group_${group.name}`)}
              </span>
              {group.tabs.map((name) => (
                <button
                  key={name}
                  type="button"
                  role="tab"
                  aria-selected={tab === name}
                  onClick={() => setTab(name)}
                  className={`${NAV} aria-selected:bg-accent aria-selected:text-white`}
                >
                  <Icon name={ICONS[name]} />
                  {t(`admin.tab_${name}`)}
                </button>
              ))}
            </Fragment>
          ))}
        </div>
        <div className="mt-auto flex flex-col gap-0.5">
          {/* The owner has it beside the backup. */}
          {deputy && (
            <button type="button" className={NAV} onClick={() => setChanging(true)}>
              <Icon name="edit" />
              {t("admin.change_password")}
            </button>
          )}
          <button type="button" className={NAV} onClick={() => void lock()}>
            <Icon name="lock" />
            {t("admin.lock")}
          </button>
        </div>
        {changing && <ChangePasswordModal onClose={() => setChanging(false)} />}
      </aside>
      <main role="tabpanel" className={PAGE}>
        {tab === "rooms" && <RoomsTab />}
        {tab === "pcs" && <PcsTab />}
        {tab === "policy" && <PolicyTab />}
        {tab === "freeze" && <FreezeTab />}
        {tab === "soft" && <SoftTab onBackup={() => setTab("backup")} />}
        {tab === "internet" && <InternetTab />}
        {tab === "students" && (pins ? <PinsPage cards={pins} /> : <StudentsTab />)}
        {tab === "teachers" && <TeachersTab />}
        {tab === "update" && <UpdateTab />}
        {tab === "backup" && <BackupTab />}
        {tab === "audit" && <AuditTab />}
      </main>
    </div>
  );
}
