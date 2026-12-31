import { Button, Icon, IconButton, t, type IconName, type TextKey } from "@linor/ui-kit";
import { useEffect } from "react";
import { closeNotice, openFolder, type Notice } from "../api";
import { useLeft } from "../left";

type Params = Notice["params"];

const BAD = "text-danger";
const save = (p: Params) => (p.folder === undefined ? t("notice.save_open") : t("notice.save_folder", p));

/** Icon, colour, headline and text of every code that the agent and this program send. */
const NOTICES: Record<string, [IconName, string, TextKey, TextKey | ((p: Params) => string)]> = {
  hand_up: ["hand", "", "notice.hand_up", "notice.hand_up_text"],
  watched: ["eye", "", "notice.watched", "notice.watched_text"],
  file_received: [
    "collect",
    "text-link",
    "notice.file_received",
    (p) => t(p.count === "1" ? "notice.file_one" : "notice.file_many", p),
  ],
  app_blocked: ["ban", BAD, "notice.app_blocked", "notice.app_blocked_text"],
  submitted: ["check", "text-green", "notice.submitted", (p) => p.name ?? ""],
  submit_too_large: ["warn", BAD, "notice.submit_too_large", "notice.submit_too_large_text"],
  submit_bad_name: ["warn", BAD, "notice.submit_bad_name", "notice.submit_bad_name_text"],
  submit_failed: ["warn", BAD, "notice.submit_failed", "notice.submit_failed_text"],
  power_shutdown: ["power", BAD, "notice.power_shutdown", save],
  power_restart: ["restore", BAD, "notice.power_restart", save],
  reboot_soon: ["restore", BAD, "notice.power_restart", save],
  power_logoff: ["person", BAD, "notice.power_logoff", "notice.save_open"],
  maintenance_soon: ["refresh", BAD, "notice.maintenance_soon", "notice.maintenance_soon_text"],
  frozen_info: ["snow", "", "notice.frozen_info", save],
  disk_low: ["file", BAD, "notice.disk_low", "notice.disk_low_text"],
  overlay_warning: ["warn", BAD, "notice.overlay_warning", "notice.overlay_warning_text"],
  overlay_critical: ["warn", BAD, "notice.overlay_critical", "notice.overlay_critical_text"],
};

/** `telegram.exe` is called Telegram. */
function appName(app: string): string {
  const name = app.replace(/\.exe$/i, "");
  return name.charAt(0).toUpperCase() + name.slice(1);
}

/** News in the corner of the screen. */
export function NoticeView({ notice }: { notice: Notice }) {
  const { seq, code, folder } = notice;
  const left = useLeft(seq, notice.duration_s, notice.ends_ms);
  useEffect(() => {
    if (left === 0) closeNotice(seq);
  }, [left, seq]);

  const params: Params = { ...notice.params, seconds: String(left) };
  if (params.app !== undefined) params.app = appName(params.app);
  const [icon, color, head, text] = NOTICES[code] ?? (["message", "", "app.name", () => code] as const);
  return (
    <main role="status" className="flex h-full overflow-y-auto bg-white py-3 pr-11 pl-4.5">
      <Icon name={icon} className={`my-auto mr-3.5 size-6 ${color}`} />
      <div className="my-auto min-w-0 flex-1 leading-snug wrap-anywhere">
        <strong className="block text-[1.0625rem]">{t(head, params)}</strong>
        <p>{typeof text === "function" ? text(params) : t(text, params)}</p>
        {folder !== null && (
          <Button small kind="secondary" className="mt-1.5 min-h-8!" onClick={openFolder}>
            {t("files.open")}
          </Button>
        )}
      </div>
      <IconButton icon="x" label={t("common.close")} className="absolute top-1 right-1" onClick={() => closeNotice(seq)} />
    </main>
  );
}
