import { Button, Card, SelectField, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { ConfirmModal } from "../components/ConfirmModal";
import { useStore } from "../store";
import { dateText } from "../text";
import { dayStart } from "./JournalPage";

const VALID_DAYS = 365;
const REFRESH_MS = 5_000;

/** `YYYY-MM-DD` of the local day that is `plus` days away. */
function dayText(plus: number): string {
  const d = new Date();
  d.setDate(d.getDate() + plus);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

function IssueModal({ teacher, onIssue, onClose }: {
  teacher: api.Candidate;
  onIssue: (args: api.IssueArgs) => void;
  onClose: () => void;
}) {
  const rooms = useStore((s) => s.rooms);
  const [all, setAll] = useState(false);
  const [chosen, setChosen] = useState<string[]>([]);
  const [role, setRole] = useState("teacher");
  const [net, setNet] = useState(true);
  const [from, setFrom] = useState(() => dayText(-1));
  const [to, setTo] = useState(() => dayText(VALID_DAYS));
  const start = dayStart(from);
  const end = dayStart(to, 1);
  const period = start !== null && end !== null && start < end && to >= dayText(0);
  const ready = period && (all || chosen.length > 0);
  return (
    <ConfirmModal
      title={t("teachers.add")}
      action={t("teachers.save_permit")}
      disabled={!ready}
      onConfirm={() => {
        if (start === null || end === null) return;
        onIssue({
          teacher_pk: teacher.teacher_pk,
          admin_pk: teacher.admin_pk,
          name: teacher.name,
          rooms: all ? null : chosen,
          admin: role === "admin",
          net,
          not_before_ms: start,
          not_after_ms: end - 1,
        });
      }}
      onClose={onClose}
    >
      <div className="space-y-3">
        <p className="font-medium">{teacher.name}</p>
        <p role="note" className="rounded-md bg-warn/10 p-3 text-warn">
          {t("teachers.compare")} <strong className="font-mono text-base select-text">{teacher.code}</strong>
        </p>
        {teacher.known && (
          <p role="note" className="rounded-md bg-warn/10 p-3 text-warn">
            {t("teachers.replaces", { name: teacher.name })}
          </p>
        )}
        <fieldset>
          <legend className="mb-1 font-medium">{t("teachers.rooms")}</legend>
          <Check label={t("teachers.all_rooms")} on={all} onChange={setAll} />
          {rooms.map((room) => (
            <Check
              key={room.room_id}
              label={room.name}
              on={all || chosen.includes(room.room_id)}
              disabled={all}
              onChange={(on) =>
                setChosen(on ? [...chosen, room.room_id] : chosen.filter((id) => id !== room.room_id))
              }
            />
          ))}
        </fieldset>
        <SelectField
          label={t("teachers.role")}
          value={role}
          onChange={setRole}
          options={[
            { value: "teacher", text: t("teachers.role_teacher") },
            { value: "admin", text: t("teachers.role_admin") },
          ]}
        />
        <Check label={t("teachers.net")} on={net} onChange={setNet} />
        <div className="flex gap-3">
          <TextField className="flex-1" type="date" label={t("teachers.from")} value={from} onChange={setFrom} />
          <TextField
            className="flex-1"
            type="date"
            label={t("teachers.to")}
            value={to}
            onChange={setTo}
            error={period ? undefined : t("teachers.bad_period")}
          />
        </div>
      </div>
    </ConfirmModal>
  );
}

/** Permits of the organization; only its owner sees them. */
export function TeachersTab() {
  const { run, notify } = useStore();
  const [permits, setPermits] = useState<api.PermitInfo[]>([]);
  const [adding, setAdding] = useState<api.Candidate>();
  const [dialog, setDialog] = useState<"mine" | api.PermitInfo>();
  const [waiting, setWaiting] = useState<string[]>([]);
  const load = useCallback(async () => {
    setPermits(await api.permitList());
    setWaiting(await api.revocationsWaiting());
  }, []);
  useEffect(() => {
    void run(load);
    const timer = setInterval(() => {
      // The section may have closed itself; its event opens another page.
      api.revocationsWaiting().then(setWaiting, () => undefined);
    }, REFRESH_MS);
    return () => clearInterval(timer);
  }, [run, load]);

  const choose = () =>
    run(async () => {
      const path = await api.chooseTeacherFile();
      if (path !== null) setAdding(await api.permitCandidate(path));
    });
  /** Asks for the place of the file for the teacher. */
  const give = (name: string, action: (path: string) => Promise<void>) =>
    run(async () => {
      const path = await api.choosePermitTarget(name);
      if (path === null) return;
      await action(path);
      setAdding(undefined);
      notify(t("teachers.permit_saved"));
      await load();
    });

  const change = (action: () => Promise<void>, done: string) => {
    setDialog(undefined);
    void run(async () => {
      await action();
      notify(done);
      await load();
    });
  };

  return (
    <>
      <div className="flex gap-3">
        <Button onClick={() => void choose()}>{t("teachers.add")}</Button>
        <Button kind="secondary" onClick={() => setDialog("mine")}>
          {t("teachers.renew_mine")}
        </Button>
      </div>
      {waiting.length > 0 && (
        <div role="note" className="mt-4 rounded-md bg-warn/10 p-3 text-warn">
          <p className="font-medium">
            {t("revocations.waiting", { count: waiting.length, list: waiting.join(", ") })}
          </p>
          <p className="mt-1">{t("revocations.lan_note")}</p>
        </div>
      )}
      <Card className="mt-4">
        <table className="w-full">
          <thead>
            <tr className="text-left text-xs text-muted">
              <th className="py-1 pr-3 font-normal">{t("teachers.name")}</th>
              <th className="py-1 pr-3 font-normal">{t("teachers.role")}</th>
              <th className="py-1 pr-3 font-normal">{t("teachers.rooms")}</th>
              <th className="py-1 pr-3 font-normal">{t("teachers.period")}</th>
              <th className="py-1 pr-3 font-normal">{t("teachers.state")}</th>
              <th />
            </tr>
          </thead>
          <tbody className="divide-y divide-line">
            {permits.map((p) => (
              <tr key={p.serial}>
                <td className="py-2 pr-3">
                  {p.mine ? t("teachers.me", { name: p.name }) : p.name}
                  <span className="ml-2 font-mono text-xs text-muted">{p.code}</span>
                </td>
                <td className="py-2 pr-3">
                  {t(p.admin ? "teachers.role_admin" : "teachers.role_teacher")}
                  {!p.net && <div className="text-xs text-muted">{t("teachers.lan_only")}</div>}
                </td>
                <td className="py-2 pr-3">{p.rooms === null ? t("teachers.all_rooms") : p.rooms.join(", ")}</td>
                <td className="py-2 pr-3 whitespace-nowrap">
                  {dateText(p.not_before_ms)} - {dateText(p.not_after_ms)}
                </td>
                <td className={`py-2 pr-3 ${p.state === "active" ? "text-ok" : "text-warn"}`}>
                  {t(`teachers.state_${p.state}`)}
                </td>
                <td className="py-2 text-right">
                  {!p.mine && p.state !== "revoked" && (
                    <div className="flex justify-end gap-2">
                      <Button
                        kind="secondary"
                        onClick={() => void give(p.name, (path) => api.permitExtend(p.serial, path))}
                      >
                        {t("teachers.extend")}
                      </Button>
                      <Button kind="secondary" onClick={() => setDialog(p)}>
                        {t("teachers.revoke")}
                      </Button>
                    </div>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Card>
      {dialog === "mine" && (
        <ConfirmModal
          title={t("teachers.renew_mine")}
          action={t("teachers.renew_mine")}
          onConfirm={() => change(api.permitRenewMine, t("settings.permit_renewed"))}
          onClose={() => setDialog(undefined)}
        >
          <p>{t("teachers.renew_mine_help")}</p>
        </ConfirmModal>
      )}
      {typeof dialog === "object" && (
        <ConfirmModal
          title={t("teachers.revoke")}
          action={t("teachers.revoke_do")}
          danger
          onConfirm={() => change(() => api.permitRevoke(dialog.serial), t("teachers.revoked", { name: dialog.name }))}
          onClose={() => setDialog(undefined)}
        >
          <p>{t("teachers.revoke_confirm", { name: dialog.name })}</p>
        </ConfirmModal>
      )}
      {adding && (
        <IssueModal
          teacher={adding}
          onIssue={(args) => void give(args.name, (path) => api.permitIssue(args, path))}
          onClose={() => setAdding(undefined)}
        />
      )}
    </>
  );
}
