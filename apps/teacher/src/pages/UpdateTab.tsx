import { Button, errorText, t, Tag, type Tone } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import * as api from "../api";
import { ConfirmModal } from "../components/ConfirmModal";
import { Empty, PageHead } from "../components/PageHead";
import { TD as CELL, TH as HEAD } from "../components/table";
import { LoadError, useLoad } from "../load";
import { useStore } from "../store";
import { dateText, whenText } from "../text";

const REFRESH_MS = 1_000;
const PACKAGE = ".lnrpkg";

const TONES: Partial<Record<api.PcUpdateState, Tone>> = {
  current: "green",
  outdated: "yellow",
  sending: "blue",
  waiting: "blue",
  rolled_back: "red",
  error: "red",
};
const TILES: Partial<Record<api.PcUpdateState, string>> = {
  current: "bg-ok-soft text-ok",
  sending: "bg-link-soft text-link",
  rolled_back: "bg-danger-soft text-danger-strong",
  error: "bg-danger-soft text-danger-strong",
};

function stateText(pc: api.PcUpdate): string {
  switch (pc.state) {
    case "unknown":
      return pc.online ? t("pc.online") : t("pc.offline");
    case "offline":
      return t("pc.offline");
    case "sending":
      return t("update.state_sending", { percent: pc.percent });
    case "rolled_back":
      return t("update.state_rolled_back", { version: pc.version ?? "" });
    case "error":
      return pc.error === "update_need_setup"
        ? t("update.need_setup")
        : `${t("update.state_error")}: ${errorText(pc.error ?? "")}`;
    default:
      return t(`update.state_${pc.state}`);
  }
}

function tileText(pc: api.PcUpdate): string {
  if (pc.version === null || !["current", "outdated", "unknown"].includes(pc.state)) return stateText(pc);
  return pc.state === "outdated" ? t("update.old", { version: pc.version }) : pc.version;
}

/** The new version can be sent to this computer. */
const ready = (pc: api.PcUpdate) => ["outdated", "waiting", "error"].includes(pc.state);
const names = (pcs: api.PcUpdate[]) => pcs.map((pc) => pc.pc_name).join(", ");

/** One of the three steps, green when it is behind. */
function Step({ n, title, tone, children }: { n: number; title: string; tone: string; children: ReactNode }) {
  return (
    <li className={`min-w-0 flex-1 basis-60 px-5.5 pt-5 pb-5 ${tone}`}>
      <div className="flex items-end gap-3">
        <span aria-hidden className="font-tall text-5xl leading-[0.8] font-extrabold">
          {n}
        </span>
        <h2 className="text-lg leading-none font-extrabold">{title}</h2>
      </div>
      <div className="mt-3 font-semibold">{children}</div>
    </li>
  );
}

/** The minutes of the trial, those behind are tall. */
function Minutes({ gone, all }: { gone: number; all: number }) {
  return (
    <div aria-hidden className="mt-3 flex h-6.5 items-end gap-1">
      {Array.from({ length: all }, (_, i) => (
        <span key={i} className={`w-2 bg-ink ${i < gone ? "h-full" : "h-1.5"}`} />
      ))}
    </div>
  );
}

/** What is going on with all the computers, before their tiles. */
function Banner({ tone, title, text, children }: { tone: string; title: string; text: string; children?: ReactNode }) {
  return (
    <section className={`mb-6 flex flex-wrap items-center gap-x-8 gap-y-4 rounded-lg px-7 py-6.5 ${tone}`}>
      <div className="min-w-0 flex-1 basis-95">
        <h2 className="font-tall text-5xl leading-[0.95] font-extrabold">{title}</h2>
        <p className="mt-2.5 text-[1.0625rem] font-semibold">{text}</p>
      </div>
      {children}
    </section>
  );
}

function Tile({ pc }: { pc: api.PcUpdate }) {
  return (
    <li
      className={`relative flex min-h-21 flex-col justify-between overflow-hidden rounded-md px-3 py-2.5 ${TILES[pc.state] ?? "bg-ground text-muted"}`}
    >
      <strong className="truncate font-tall text-[1.625rem] leading-none font-extrabold">{pc.pc_name}</strong>
      <span className="text-sm leading-tight font-semibold">{tileText(pc)}</span>
      {pc.state === "sending" && (
        <progress
          className="absolute inset-x-0 bottom-0 h-1.5! w-full rounded-none! bg-transparent!"
          max={100}
          value={pc.percent}
        />
      )}
    </li>
  );
}

/** Update of the student programs (3.3). */
export function UpdateTab() {
  const { rooms, run, notify } = useStore();
  const [status, setStatus] = useState<api.UpdateStatus>();
  const [chosen, setChosen] = useState<string>();
  const [working, setWorking] = useState(false);
  const [asking, setAsking] = useState<"go_on" | "to_all">();

  const { load, failed } = useLoad(useCallback(async () => setStatus(await api.updateStatus()), []));
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), REFRESH_MS);
    return () => clearInterval(timer);
  }, [load]);

  const act = useCallback(
    async (action: () => Promise<void>) => {
      setWorking(true);
      await run(action);
      await load();
      setWorking(false);
    },
    [run, load],
  );
  const take = useCallback(
    (path: string) =>
      act(async () => {
        await api.updateLoadPackage(path);
        notify(t("update.loaded"));
      }),
    [act, notify],
  );
  useEffect(() => {
    const stop = api.onFilesDropped((paths) => {
      const path = paths.find((p) => p.toLowerCase().endsWith(PACKAGE));
      if (path !== undefined) void take(path);
    });
    return () => void stop.then((f) => f());
  }, [take]);
  const choose = () =>
    run(async () => {
      const path = await api.choosePackage();
      if (path !== null) await take(path);
    });

  const problem = <LoadError text={failed} onRetry={() => void load()} />;
  if (status === undefined) return problem;
  const { package: pack, tested, proving, pcs } = status;
  const target = pcs.find((pc) => pc.agent_pk === chosen && ready(pc));
  const sending = pcs.filter((pc) => pc.state === "sending");
  const waiting = pcs.filter((pc) => pc.state === "waiting");
  const current = pcs.filter((pc) => pc.state === "current");
  const back = pcs.filter((pc) => pc.state === "rolled_back");
  const off = pcs.filter((pc) => pc.state === "offline");
  const trying = pack !== null && !tested && proving === null;
  const many = rooms.length > 1;

  const stop = (kind: "on" | "bare") =>
    sending.length > 0 && (
      <Button kind={kind} icon={kind === "bare" ? "x" : undefined} onClick={() => void run(api.updateStop).then(load)}>
        {t("update.stop")}
      </Button>
    );
  const auto = (
    <label className="flex items-start gap-2.5">
      <input
        type="checkbox"
        className="mt-px"
        checked={status.auto}
        disabled={working || (!tested && !status.auto)}
        onChange={(e) => {
          const on = e.target.checked;
          void act(() => api.updateAutoSet(on));
        }}
      />
      <span>
        {t("update.auto")}
        <span className="mt-0.5 block text-sm text-muted">{t("update.auto_help")}</span>
      </span>
    </label>
  );

  const banner =
    pack === null ? (
      <Banner tone="bg-ground" title={t("update.none_title")} text={t("update.none_text")}>
        <Button icon="file" disabled={working} onClick={() => void choose()}>
          {t("update.choose")}
        </Button>
      </Banner>
    ) : status.rolled_back ? (
      <Banner
        tone="bg-danger text-white"
        title={t("update.stopped_title")}
        text={t("update.rolled_back", { names: names(back) })}
      >
        <Button kind="on" disabled={working} onClick={() => setAsking("go_on")}>
          {t("update.go_on", { count: back.length })}
        </Button>
      </Banner>
    ) : tested && sending.length + waiting.length > 0 ? (
      <Banner
        tone="bg-link text-white"
        title={t("update.sending_title", { done: current.length, total: pcs.length })}
        text={t("update.sending_text")}
      >
        {stop("on")}
      </Banner>
    ) : tested && current.length > 0 && !pcs.some(ready) ? (
      <Banner
        tone="bg-green text-white"
        title={t("update.done_title")}
        text={[
          t("update.done_text", { count: current.length, version: pack.version }),
          off.length > 0 && t(status.auto ? "update.done_auto" : "update.done_off", { names: names(off) }),
        ]
          .filter(Boolean)
          .join(" ")}
      />
    ) : null;

  const [done, now, later] = ["bg-green text-white", "bg-sun", "bg-sunk"];
  const tried = [...sending, ...waiting][0];
  return (
    <>
      <PageHead title={t("admin.tab_update")} help={t("update.help")}>
        {pack !== null && (
          <Button kind="secondary" icon="file" disabled={working} onClick={() => void choose()}>
            {t("update.choose")}
          </Button>
        )}
      </PageHead>
      {problem}
      {pcs.length === 0 && <Empty icon="apps" title={t("pcs.empty_title")} text={t("pcs.empty_text")} />}
      {pcs.length > 0 && banner !== null && (
        <>
          {banner}
          {rooms.map((room) => {
            const own = pcs.filter((pc) => pc.room_id === room.room_id);
            return (
              own.length > 0 && (
                <section key={room.room_id} className="mb-5">
                  {many && <h2 className="mb-2 font-bold">{room.name}</h2>}
                  <ul className="grid grid-cols-[repeat(auto-fill,minmax(9.375rem,1fr))] gap-1.5">
                    {own.map((pc) => (
                      <Tile key={pc.agent_pk} pc={pc} />
                    ))}
                  </ul>
                </section>
              )
            );
          })}
          {pack !== null && !status.rolled_back && <div className="mt-6">{auto}</div>}
        </>
      )}
      {pcs.length > 0 && banner === null && pack !== null && (
        <>
          <ol className="mb-7 flex flex-wrap overflow-hidden rounded-lg">
            <Step n={1} title={t("update.step_package")} tone={done}>
              {t("update.package", {
                version: pack.version,
                size: Math.max(1, Math.round(status.size / 1_048_576)),
                date: dateText(pack.created_ms),
              })}
            </Step>
            <Step n={2} title={t("update.step_try")} tone={tested ? done : now}>
              {tested ? (
                t("update.tested")
              ) : proving !== null ? (
                <>
                  {t("update.proving", {
                    name: proving.pc_name,
                    count: Math.floor(proving.for_s / 60),
                    left: Math.max(1, Math.ceil(proving.left_s / 60)),
                  })}
                  <Minutes
                    gone={Math.floor(proving.for_s / 60)}
                    all={Math.ceil((proving.for_s + proving.left_s) / 60)}
                  />
                </>
              ) : tried ? (
                `${tried.pc_name}: ${stateText(tried)}`
              ) : (
                t("update.step_try_help")
              )}
            </Step>
            <Step n={3} title={t("update.step_all")} tone={tested ? now : later}>
              {t(tested ? "update.step_all_now" : "update.step_all_help")}
            </Step>
          </ol>
          <div className="flex flex-wrap items-start gap-x-7 gap-y-3">
            <div className="flex flex-wrap gap-2">
              {trying && (
                <Button
                  icon="run"
                  disabled={working || target === undefined}
                  onClick={() => target && void act(() => api.updatePush([target.agent_pk]))}
                >
                  {target ? t("update.try_on", { name: target.pc_name }) : t("update.try_one")}
                </Button>
              )}
              <Button
                kind={trying ? "secondary" : "primary"}
                icon="send"
                disabled={working || !tested || !pcs.some(ready)}
                onClick={() => setAsking("to_all")}
              >
                {t("update.to_all")}
              </Button>
              {stop("bare")}
            </div>
            {auto}
          </div>
          <h2 className="mt-8 mb-2 text-lg font-extrabold">{t("admin.tab_pcs")}</h2>
          <table className="w-full tabular-nums">
            <thead>
              <tr>
                {trying && <th className={`${HEAD} w-10 pl-3`} />}
                <th className={`${HEAD} pl-3`}>{t("pcs.name")}</th>
                {many && <th className={HEAD}>{t("policy.room")}</th>}
                <th className={HEAD}>{t("pcs.version")}</th>
                <th className={HEAD}>{t("pcs.state")}</th>
                <th className={`${HEAD} text-right! max-md:hidden`}>{t("pcs.last_seen")}</th>
              </tr>
            </thead>
            <tbody>
              {rooms.flatMap((room) =>
                pcs
                  .filter((pc) => pc.room_id === room.room_id)
                  .map((pc) => (
                    <tr key={pc.agent_pk}>
                      {trying && (
                        <td className={`${CELL} pl-3`}>
                          <input
                            type="radio"
                            name="update-target"
                            className="block"
                            aria-label={t("update.pick", { name: `${room.name}, ${pc.pc_name}` })}
                            checked={target === pc}
                            disabled={!ready(pc)}
                            onChange={() => setChosen(pc.agent_pk)}
                          />
                        </td>
                      )}
                      <td className={`${CELL} pl-3 font-bold`}>{pc.pc_name}</td>
                      {many && <td className={CELL}>{room.name}</td>}
                      <td className={CELL}>{pc.version ?? "–"}</td>
                      <td className={CELL}>
                        {pc.state === "error" && pc.error !== "update_need_setup" ? (
                          <span className="font-semibold text-danger">{stateText(pc)}</span>
                        ) : (
                          <Tag tone={TONES[pc.state] ?? "grey"}>
                            {proving?.pc_name === pc.pc_name && pc.state === "current"
                              ? t("update.state_proving")
                              : stateText(pc)}
                          </Tag>
                        )}
                        {pc.state === "sending" && <progress className="ml-3 w-32" max={100} value={pc.percent} />}
                      </td>
                      <td className={`${CELL} text-right max-md:hidden`}>
                        {pc.online ? t("pcs.now") : pc.last_seen_ms === null ? "–" : whenText(pc.last_seen_ms)}
                      </td>
                    </tr>
                  )),
              )}
            </tbody>
          </table>
        </>
      )}
      {asking === "go_on" && (
        <ConfirmModal
          title={t("update.go_on_ask", { count: back.length })}
          action={t("update.go_on_do")}
          onConfirm={() => {
            setAsking(undefined);
            void act(api.updateGoOn);
          }}
          onClose={() => setAsking(undefined)}
        >
          <p>{t("update.go_on_confirm", { version: pack?.version ?? "" })}</p>
        </ConfirmModal>
      )}
      {asking === "to_all" && (
        <ConfirmModal
          title={t("update.to_all")}
          action={t("update.to_all")}
          onConfirm={() => {
            setAsking(undefined);
            void act(() => api.updatePush("all"));
          }}
          onClose={() => setAsking(undefined)}
        >
          <p>{t("update.to_all_confirm", { count: pcs.filter(ready).length })}</p>
        </ConfirmModal>
      )}
    </>
  );
}
