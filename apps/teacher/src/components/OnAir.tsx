import { Button, t } from "@linor/ui-kit";
import * as api from "../api";
import { micStop, useLevel } from "../mic";
import { useStore } from "../store";
import { mbps } from "../text";

const BAR = "flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-line bg-accent px-6 py-2 text-white";

function MicLevel() {
  const level = useLevel((s) => s.level);
  return <meter aria-label={t("audio.level")} value={level} className="w-20" />;
}

/** What the class sees and hears now. It is on every page: the pages do not stop it (V10S-06). */
export function OnAir() {
  const { snapshot, run } = useStore();
  if (!snapshot) return null;
  const { demo } = snapshot;
  const voice = snapshot.audio && snapshot.lesson?.mine === true;
  return (
    <>
      {demo && (
        <div role="status" className={BAR}>
          <span className="font-medium">{t("demo.running", { shown: demo.shown, total: demo.targets })}</span>
          <span className="tabular-nums">
            {t("demo.speed", { level: demo.level, speed: mbps(demo.kbps) })}
          </span>
          <Button kind="secondary" className="ml-auto text-ink" onClick={() => void run(api.demoStop)}>
            {t("demo.stop")}
          </Button>
        </div>
      )}
      {voice && (
        <div role="status" className={BAR}>
          <span className="font-medium">{t("audio.running")}</span>
          <MicLevel />
          <Button kind="secondary" className="ml-auto text-ink" onClick={() => void run(micStop)}>
            {t("audio.stop")}
          </Button>
        </div>
      )}
    </>
  );
}
