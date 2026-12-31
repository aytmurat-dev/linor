import { Button, Desks, Note, SelectField, t, Tag, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { ConfirmModal } from "../components/ConfirmModal";
import { Empty, PageHead } from "../components/PageHead";
import { TD, TH } from "../components/table";
import { useStore } from "../store";
import { dateInput, dateText, dayStart } from "../text";

const VALID_DAYS = 365;
const DAY_MS = 86_400_000;
/** The end is told so many days before. */
const SOON_DAYS = 30;
const REFRESH_MS = 5_000;
const TONES = { active: "green", future: "blue", expired: "grey", revoked: "red" } as const;

const daysAway = (days: number) => Date.now() + days * DAY_MS;

/** The code of the file is compared by voice before the permit is written. */
function IssuePanel({ teacher, onIssue, onClose }: {
  teacher: api.Candidate;
  onIssue: (args: api.IssueArgs) => void;
  onClose: () => void;
}) {
  const rooms = useStore((s) => s.rooms);
  const [all, setAll] = useState(false);
  const [chosen, setChosen] = useState<string[]>([]);
  const [role, setRole] = useState("teacher");
  const [net, setNet] = useState(true);
  const [from, setFrom] = useState(() => dateInput(daysAway(-1)));
  const [to, setTo] = useState(() => dateInput(daysAway(VALID_DAYS)));
  const start = dayStart(from);
  const end = dayStart(to, 1);
  const period = start !== null && end !== null && start < end && to >= dateInput(Date.now());
  const ready = period && (all || chosen.length > 0);
  const issue = () => {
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
  };
  return (
    <section aria-label={t("teachers.add")} className="mb-7 rounded-lg bg-ground px-5.5 pt-5 pb-5.5">
      <div className="grid gap-x-8 gap-y-6 lg:grid-cols-2">
        <div>
          <h2 className="text-xl leading-tight font-extrabold">{t("teachers.compare_title")}</h2>
          <p className="mt-2">{t("teachers.compare", { name: teacher.name })}</p>
          <strong className="mt-4 block font-tall text-5xl leading-tight font-extrabold tracking-wide break-all select-text">
            {teacher.code}
          </strong>
          {teacher.known && (
            <Note role="note" className="mt-4">
              {t("teachers.replaces", { name: teacher.name })}
            </Note>
          )}
        </div>
        <div className="space-y-4">
          <SelectField
            label={t("teachers.role")}
            value={role}
            onChange={setRole}
            options={[
              { value: "teacher", text: t("teachers.role_teacher") },
              { value: "admin", text: t("teachers.role_admin") },
            ]}
          />
          <fieldset>
            <legend className="mb-1.5 font-bold">{t("teachers.rooms")}</legend>
            <div className="flex flex-wrap gap-x-5 gap-y-2">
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
            </div>
          </fieldset>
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
          <Check label={t("teachers.net")} on={net} onChange={setNet} />
        </div>
      </div>
      <div className="mt-6 flex flex-wrap gap-2">
        <Button disabled={!ready} onClick={issue}>
          {t("teachers.save_permit")}
        </Button>
        <Button kind="secondary" onClick={onClose}>
          {t("common.cancel")}
        </Button>
      </div>
    </section>
  );
}

function ExtendModal({ permit, onSave, onClose }: {
  permit: api.PermitInfo;
  onSave: (untilMs: number) => void;
  onClose: () => void;
}) {
  const [to, setTo] = useState(() => dateInput(daysAway(VALID_DAYS)));
  const end = dayStart(to, 1);
  const ready = end !== null && to >= dateInput(Date.now());
  return (
    <ConfirmModal
      title={t("teachers.extend_title")}
      action={t("teachers.extend_do")}
      disabled={!ready}
      onConfirm={() => end !== null && onSave(end - 1)}
      onClose={onClose}
    >
      <p>
        <strong>{permit.name}</strong>, {roomsText(permit)}
      </p>
      <TextField
        className="mt-4"
        type="date"
        label={t("teachers.new_end")}
        value={to}
        onChange={setTo}
        error={ready ? undefined : t("teachers.bad_period")}
      />
      <p className="mt-3">{t("teachers.extend_text", { name: permit.name })}</p>
    </ConfirmModal>
  );
}

const roomsText = (p: api.PermitInfo) => (p.rooms === null ? t("teachers.all_rooms") : p.rooms.join(", "));
const daysLeft = (p: api.PermitInfo) => Math.ceil((p.not_after_ms - Date.now()) / DAY_MS);
const isSoon = (p: api.PermitInfo) => p.state === "active" && daysLeft(p) <= SOON_DAYS;
const stateText = (p: api.PermitInfo) =>
  isSoon(p) ? t("teachers.ends_in", { count: daysLeft(p) }) : t(`teachers.state_${p.state}`);
const canChange = (p: api.PermitInfo) => !p.mine && p.state !== "revoked";

/** The computers that have not heard of a revocation; they still let that teacher in. */
function Waiting({ names, all }: { names: string[]; all: string[] }) {
  return (
    <section role="note" className="mt-6 flex flex-wrap items-center gap-x-6 gap-y-4 rounded-lg bg-sun-soft px-5.5 py-5">
      <div className="min-w-0 flex-1 basis-80">
        <h2 className="text-lg leading-tight font-extrabold">{t("revocations.waiting", { count: names.length })}</h2>
        <p className="mt-1">{t("revocations.waiting_text", { list: names.join(", ") })}</p>
      </div>
      {all.length > 0 && (
        <Desks
          label={t("revocations.reached", { count: all.length - names.length, total: all.length })}
          on={all.map((name) => !names.includes(name))}
          columns={Math.max(6, Math.ceil(all.length / 3))}
        />
      )}
    </section>
  );
}

/** Permits of the organization; only its owner sees them. */
export function TeachersTab() {
  const { run, notify } = useStore();
  const [permits, setPermits] = useState<api.PermitInfo[]>([]);
  const [adding, setAdding] = useState<api.Candidate>();
  const [dialog, setDialog] = useState<"mine" | { kind: "extend" | "revoke"; permit: api.PermitInfo }>();
  const [waiting, setWaiting] = useState<string[]>([]);
  const [pcs, setPcs] = useState<string[]>([]);
  const [chosen, setChosen] = useState<string>();
  const load = useCallback(async () => {
    setPermits(await api.permitList());
    setWaiting(await api.revocationsWaiting());
    setPcs((await api.agentList()).filter((a) => a.state === "active").map((a) => a.pc_name));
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
      setDialog(undefined);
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

  const changed = permits.filter(canChange);
  // Whose permit ends first needs the page first.
  const current =
    changed.find((p) => p.serial === chosen) ??
    changed.reduce<api.PermitInfo | undefined>((a, b) => (a && a.not_after_ms <= b.not_after_ms ? a : b), undefined);
  const alone = permits.every((p) => p.mine);

  return (
    <>
      <PageHead title={t("admin.tab_teachers")} help={t("teachers.help")}>
        {!alone && (
          <Button icon="plus" onClick={() => void choose()}>
            {t("teachers.add")}
          </Button>
        )}
      </PageHead>
      {adding && (
        <IssuePanel
          key={adding.code}
          teacher={adding}
          onIssue={(args) => void give(args.name, (path) => api.permitIssue(args, path))}
          onClose={() => setAdding(undefined)}
        />
      )}
      {alone && !adding && (
        <Empty icon="key" title={t("teachers.empty_title")} text={t("teachers.empty_text")}>
          <Button icon="plus" onClick={() => void choose()}>
            {t("teachers.add")}
          </Button>
        </Empty>
      )}
      {!alone && (
        <table className="w-full tabular-nums">
          <thead>
            <tr>
              <th className={`${TH} pl-3`}>{t("teachers.name")}</th>
              <th className={TH}>{t("teachers.role")}</th>
              <th className={TH}>{t("teachers.rooms")}</th>
              <th className={TH}>{t("teachers.period")}</th>
              <th className={`${TH} text-right!`}>{t("teachers.state")}</th>
            </tr>
          </thead>
          <tbody>
            {permits.map((p) => (
              <tr key={p.serial} className={p.serial === current?.serial ? "bg-ground" : ""}>
                <td className={`${TD} pl-3 font-bold`} title={`${t("pcs.code")}: ${p.code}`}>
                  {canChange(p) ? (
                    <button
                      type="button"
                      aria-pressed={p.serial === current?.serial}
                      onClick={() => setChosen(p.serial)}
                      className="min-h-8 text-left hover:underline"
                    >
                      {p.name}
                    </button>
                  ) : p.mine ? (
                    t("teachers.me", { name: p.name })
                  ) : (
                    p.name
                  )}
                </td>
                <td className={TD}>
                  {t(p.mine ? "teachers.role_owner" : p.admin ? "teachers.role_deputy" : "teachers.role_teacher")}
                  {!p.net && <span className="block text-sm text-muted">{t("teachers.lan_only")}</span>}
                </td>
                <td className={TD}>{roomsText(p)}</td>
                <td
                  className={`${TD} lg:whitespace-nowrap`}
                  title={`${dateText(p.not_before_ms)} – ${dateText(p.not_after_ms)}`}
                >
                  {p.state === "revoked" ? "–" : dateText(p.state === "future" ? p.not_before_ms : p.not_after_ms)}
                </td>
                <td className={`${TD} text-right`}>
                  <Tag tone={isSoon(p) ? "yellow" : TONES[p.state]}>{stateText(p)}</Tag>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {current && (
        <div className="mt-6 flex flex-wrap items-center gap-x-5 gap-y-3 border-t border-line pt-5">
          <p className="min-w-0 flex-1 basis-60">
            <strong className="block">{current.name}</strong>
            <span className="text-sm text-muted">
              {`${t("teachers.permit")}: ${stateText(current)}, ${dateText(current.not_before_ms)} – ${dateText(current.not_after_ms)}`}
            </span>
          </p>
          <Button kind="secondary" icon="clock" onClick={() => setDialog({ kind: "extend", permit: current })}>
            {t("teachers.extend")}
          </Button>
          <Button kind="dangerLine" onClick={() => setDialog({ kind: "revoke", permit: current })}>
            {t("teachers.revoke")}
          </Button>
        </div>
      )}
      {waiting.length > 0 && <Waiting names={waiting} all={pcs} />}
      <Button kind="bare" small icon="key" className="mt-6" onClick={() => setDialog("mine")}>
        {t("teachers.renew_mine")}
      </Button>
      {dialog === "mine" && (
        <ConfirmModal
          title={t("teachers.renew_mine_ask")}
          action={t("revocations.reissue")}
          onConfirm={() => change(api.permitRenewMine, t("settings.permit_renewed"))}
          onClose={() => setDialog(undefined)}
        >
          <p>{t("teachers.renew_mine_help")}</p>
        </ConfirmModal>
      )}
      {typeof dialog === "object" && dialog.kind === "extend" && (
        <ExtendModal
          permit={dialog.permit}
          onSave={(untilMs) =>
            void give(dialog.permit.name, (path) => api.permitExtend(dialog.permit.serial, untilMs, path))
          }
          onClose={() => setDialog(undefined)}
        />
      )}
      {typeof dialog === "object" && dialog.kind === "revoke" && (
        <ConfirmModal
          title={t("teachers.revoke_ask")}
          action={t("teachers.revoke_do")}
          danger
          onConfirm={() =>
            change(
              () => api.permitRevoke(dialog.permit.serial),
              t("teachers.revoked", { name: dialog.permit.name }),
            )
          }
          onClose={() => setDialog(undefined)}
        >
          <p>{t("teachers.revoke_confirm", { name: dialog.permit.name })}</p>
          <p className="mt-2 font-bold">{t("org_key.no_way_back")}</p>
        </ConfirmModal>
      )}
    </>
  );
}
