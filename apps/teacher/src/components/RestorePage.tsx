import { Button, Icon, t, type IconName } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { examRuns, useStore } from "../store";
import { clock } from "../text";
import { ConfirmModal } from "./ConfirmModal";
import { EntryPage, OtherRoom, TITLE } from "./EntryPage";
import { layerTexts } from "./LessonParts";
import { LeaveQuestion } from "./Topbar";

const time = (ms: number) => clock(ms).slice(0, 5);

/** A lesson was interrupted: does what stood in the room come back? */
export function RestorePage({ room, snapshot, asks }: {
  room: string;
  snapshot: api.RoomSnapshot;
  asks: NonNullable<api.LessonInfo["asks"]>;
}) {
  const run = useStore((s) => s.run);
  const [working, setWorking] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const [asking, setAsking] = useState(false);
  const { exam, layer } = snapshot;
  const cls = snapshot.lesson?.class ?? null;
  const runs = exam !== null && examRuns(snapshot);
  const at = time(asks.at_ms);
  // The rules of an exam are the exam.
  const rows: [IconName, string][] = [
    ...(asks.locked > 0 ? [["lock", t("temp.locked", { count: asks.locked })] as [IconName, string]] : []),
    ...(runs ? [["exam", t("lesson.asks_exam", { time: time(exam.ends_ms) })] as [IconName, string]] : layerTexts(layer?.layer)),
  ];
  const act = async (action: () => Promise<void>) => {
    setWorking(true);
    await run(action);
    setWorking(false);
  };
  // The next lesson takes the rules of the exam off the computers.
  const fresh = async () => {
    if (runs) await api.examEnd();
    await api.lessonEnd();
  };
  return (
    <EntryPage scene="broken" side={<OtherRoom onClick={() => setLeaving(true)} />}>
      <div className="flex max-w-180 flex-col items-start gap-6.5">
        <div>
          <h1 className={TITLE}>{t("lesson.asks_title")}</h1>
          <p className="mt-2.5 text-lg text-muted">
            {cls === null ? t("lesson.asks", { room, time: at }) : t("lesson.asks_class", { room, class: cls, time: at })}
          </p>
        </div>
        <ul className="w-full border-b border-line text-lg font-semibold">
          {rows.map(([icon, text]) => (
            <li key={text} className="flex min-h-14.5 items-center gap-3 border-t border-line py-2.5">
              <Icon name={icon} className="size-5.5" />
              <span className="line-clamp-3 min-w-0 break-words">{text}</span>
            </li>
          ))}
        </ul>
        <div className="flex flex-wrap gap-2">
          <Button icon="restore" className="min-h-13.5! px-5.5! text-lg" disabled={working} onClick={() => void act(api.lessonGoOn)}>
            {t("lesson.go_on")}
          </Button>
          <Button kind="secondary" className="min-h-13.5! px-5! text-lg" disabled={working} onClick={() => setAsking(true)}>
            {t("lesson.fresh")}
          </Button>
        </div>
        <p className="text-xs text-muted">{t("lesson.fresh_help")}</p>
      </div>
      {asking && (
        <ConfirmModal
          title={t("lesson.fresh")}
          action={t("lesson.fresh")}
          danger
          onConfirm={() => {
            setAsking(false);
            void act(fresh);
          }}
          onClose={() => setAsking(false)}
        >
          <p>{t(runs ? "lesson.fresh_exam" : "lesson.fresh_confirm")}</p>
        </ConfirmModal>
      )}
      {leaving && <LeaveQuestion onClose={() => setLeaving(false)} />}
    </EntryPage>
  );
}
