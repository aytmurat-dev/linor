import { Button, Modal, SelectField, t } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { clock, dateTime } from "../text";

/** Who was at the lesson (7.7.2). `news` changes when a student comes. */
export function AttendanceModal({ roomId, news, onClose }: { roomId: string; news: string; onClose: () => void }) {
  const { run, notify } = useStore();
  const [lessons, setLessons] = useState<api.ClassLesson[]>();
  const [chosen, setChosen] = useState("");
  const [rows, setRows] = useState<api.Presence[]>([]);
  // An answer about another lesson must not replace the present one.
  const asked = useRef(0);

  const load = useCallback(
    (lessonId: string) =>
      run(async () => {
        const mine = ++asked.current;
        const next = await api.attendanceList(lessonId);
        if (mine === asked.current) setRows(next);
      }),
    [run],
  );
  useEffect(
    () =>
      void run(async () => {
        const list = await api.attendanceLessons(roomId);
        setLessons(list);
        setChosen(list[0]?.lesson_id ?? "");
      }),
    [roomId, run],
  );
  useEffect(() => {
    if (chosen !== "") void load(chosen);
  }, [chosen, news, load]);

  const mark = async (studentId: string, present: boolean) => {
    await run(() => api.attendanceSet(chosen, studentId, present));
    await load(chosen);
  };
  const save = () =>
    run(async () => {
      const lesson = lessons?.find((l) => l.lesson_id === chosen);
      if (!lesson) return;
      const path = await api.chooseReportTarget(
        `${t("attendance.title")} ${lesson.class} ${dateTime(lesson.started_ms).slice(0, 10)}`,
      );
      if (path === null) return;
      await api.attendanceExport(chosen, path);
      notify(t("attendance.exported"));
    });

  return (
    <Modal
      title={t("attendance.title")}
      onClose={onClose}
      footer={
        <>
          <Button kind="secondary" onClick={onClose}>
            {t("common.close")}
          </Button>
          <Button disabled={rows.length === 0} onClick={() => void save()}>
            {t("attendance.export")}
          </Button>
        </>
      }
    >
      {lessons?.length === 0 && <p className="text-muted">{t("attendance.empty")}</p>}
      {chosen !== "" && lessons && (
        <>
          <SelectField
            label={t("attendance.lesson")}
            value={chosen}
            onChange={setChosen}
            options={lessons.map((l) => ({ value: l.lesson_id, text: `${dateTime(l.started_ms).slice(0, 16)}, ${l.class}` }))}
          />
          <p className="my-3 text-muted">
            {t("attendance.count", { present: rows.filter((r) => r.present).length, total: rows.length })}
          </p>
          <table className="w-full text-left">
            <tbody>
              {rows.map((row) => (
                <tr key={row.student_id} className="border-t border-line">
                  <th scope="row" className="py-1.5 pr-3 font-medium">{row.name}</th>
                  <td className="py-1.5 pr-3 text-muted tabular-nums">
                    {[row.pc_name, row.ts_ms !== null && clock(row.ts_ms).slice(0, 5), row.guest && t("attendance.guest"), row.shared && t("attendance.shared")]
                      .filter(Boolean)
                      .join(", ")}
                  </td>
                  <td className="py-1.5 text-right">
                    <button
                      type="button"
                      aria-pressed={row.present}
                      aria-label={`${row.name}: ${t(row.present ? "attendance.present" : "attendance.absent")}`}
                      title={t("attendance.change")}
                      onClick={() => void mark(row.student_id, !row.present)}
                      className="min-w-16 rounded border border-line px-2 py-0.5 text-danger hover:bg-ground aria-pressed:text-ok"
                    >
                      {t(row.present ? "attendance.present" : "attendance.absent")}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </Modal>
  );
}
