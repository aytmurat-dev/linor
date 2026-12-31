import { Button, Note, t, type IconName, type TextKey } from "@linor/ui-kit";
import type { ReactNode } from "react";
import * as api from "../api";
import { talk, useStore } from "../store";

/** A message over the whole window, under the band. Its first words say what is wrong. */
export function Strip({ tone = "yellow", icon, role = "alert", lead, action, children }: {
  tone?: "yellow" | "red" | "pink";
  icon?: IconName;
  role?: "alert" | "status";
  lead: string;
  action?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <Note tone={tone} icon={icon} role={role} className="rounded-none border-b border-line px-6" action={action}>
      <strong className="font-extrabold">{lead}</strong> <span className="font-normal">{children}</span>
    </Note>
  );
}

const act = (text: TextKey, onClick: () => void) => (
  <Button small kind="secondary" onClick={onClick}>
    {t(text)}
  </Button>
);

export function MicStrip() {
  const { micLost, snapshot, run } = useStore();
  if (micLost === null || snapshot?.lesson?.mine !== true) return null;
  return (
    <Strip tone="red" icon="mic" lead={t("audio.lost")} action={act("audio.again", () => void run(() => talk(micLost)))}>
      {t("audio.lost_text")}
    </Strip>
  );
}

/** What is wrong in the room now, on all its pages. */
export function RoomStrips() {
  const { snapshot, takenBy, run, leaveRoom } = useStore();
  if (!snapshot) return null;
  const { pcs, lesson, quiz, exam } = snapshot;
  const mine = lesson?.mine === true;
  // The exam holds there only in part: the teacher has to look.
  const loose = exam?.ended_ms === null
    ? pcs.filter((pc) => pc.in_lesson && pc.connected && (pc.layer_error !== null || pc.partial.includes("mode")))
    : [];
  return (
    <>
      {takenBy !== null && !mine && (
        <Strip tone="red" lead={t("lesson.taken_over")} action={act("room.pick", () => void run(leaveRoom))}>
          {t("lesson.taken_over_text", { name: takenBy })}
        </Strip>
      )}
      <MicStrip />
      {snapshot.relay === false && pcs.length > 0 && !pcs.some((pc) => pc.online) && (
        <Strip tone="red" icon="wifi" lead={t("net.relay_down")} action={act("common.retry", () => void run(api.relayRetry))}>
          {t("net.relay_down_text")}
        </Strip>
      )}
      {loose.length > 0 && (
        <Strip tone="red" icon="exam" lead={t("exam.loose", { list: loose.map((pc) => pc.pc_name).join(", ") })}>
          {t("exam.loose_text")}
        </Strip>
      )}
      {quiz?.running === true && quiz.waiting && (
        <Strip tone="pink" icon="poll" role="status" lead={t("quiz.waiting")}>
          {t("quiz.waiting_text")}
        </Strip>
      )}
    </>
  );
}
