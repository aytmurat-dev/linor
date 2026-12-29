import { Button, Desks, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { HEAD, Programs, type Act } from "./LessonParts";
import { PageHead } from "./PageHead";
import { openPrograms } from "./ToolModals";

/** Programs of the whole room: what is open, what can be started, what is forbidden. */
export function AppsPanel({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const run = useStore((s) => s.run);
  const [launchers, setLaunchers] = useState<api.LauncherInfo[]>([]);
  const { room_id: roomId } = snapshot;
  const mine = snapshot.lesson?.mine === true;
  useEffect(() => void run(async () => setLaunchers(await api.launchersGet(roomId))), [run, roomId]);
  const open = openPrograms(snapshot.pcs);
  return (
    <>
      <PageHead title={t("apps.title")} help={t("apps.help")} />
      <div className="grid items-start gap-x-12 gap-y-10 lg:grid-cols-[minmax(0,1fr)_22rem]">
        <section aria-label={t("apps.open_now")} className="min-w-0">
          <h2 className={HEAD}>{t("apps.open_now")}</h2>
          {open.length === 0 && <p className="text-muted">{t("tools.no_programs")}</p>}
          <ul>
            {open.map(({ exe, count }) => (
              <li key={exe} className="flex flex-wrap items-center gap-x-5 gap-y-2 border-t border-line py-3">
                <strong className="min-w-0 flex-1 truncate" title={exe}>
                  {exe}
                </strong>
                <Desks
                  on={snapshot.pcs.map((pc) => pc.active?.exe === exe)}
                  columns={Math.max(6, Math.ceil(snapshot.pcs.length / 3))}
                  label={t("apps.on_pcs", { count })}
                />
                <span aria-hidden className="w-36 text-muted tabular-nums">
                  {t("apps.on_pcs", { count })}
                </span>
                <Button
                  kind="secondary"
                  small
                  icon="x"
                  aria-label={t("apps.close_one", { name: exe })}
                  disabled={!mine}
                  onClick={() => void act(() => api.appClose("all", exe))}
                >
                  {t("tools.do_close")}
                </Button>
              </li>
            ))}
          </ul>
        </section>
        <div className="flex min-w-0 flex-col gap-10">
          <section aria-label={t("apps.run_all")}>
            <h2 className={HEAD}>{t("apps.run_all")}</h2>
            {launchers.length === 0 && <p className="text-muted">{t("tools.no_launchers")}</p>}
            <div className="grid grid-cols-2 gap-2">
              {launchers.map(({ id, name }) => (
                <Button
                  key={id}
                  kind="secondary"
                  icon="run"
                  className="justify-start text-left"
                  disabled={!mine}
                  onClick={() => void act(() => api.appRun("all", id))}
                >
                  <span className="min-w-0 truncate">{name}</span>
                </Button>
              ))}
            </div>
          </section>
          <Programs snapshot={snapshot} act={act} />
        </div>
      </div>
    </>
  );
}
