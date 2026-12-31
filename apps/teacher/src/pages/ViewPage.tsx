import { Button, errorText, Icon, IconButton, setLang, t, TileCanvas, Toasts, type IconName, type TileSource } from "@linor/ui-kit";
import type { InputMode } from "@linor/proto";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as api from "../api";
import { Ground, MicLevel } from "../components/Band";
import { MicStrip } from "../components/Strips";
import { Rail } from "../components/Rail";
import { AssignModal } from "../components/SeatingModal";
import { micStop } from "../mic";
import { hideNotice, reportResults, useNotices, useStore } from "../store";

const MODES: [InputMode, IconName][] = [
  ["none", "eye"],
  ["shared", "cursor"],
  ["exclusive", "whole"],
];
/** The stream comes back by itself; the pause doubles. */
const AGAIN_MS = 3_000;
const AGAIN_MAX_MS = 15_000;
/** The computer itself does not answer. */
const GONE = ["view_lost", "offline", "timeout"];

/** What lies on the picture instead of it. */
function Cover({ colour, icon, children }: { colour: string; icon?: IconName; children: ReactNode }) {
  return (
    <div className={`absolute inset-0 flex animate-pop flex-col items-center justify-center gap-4 overflow-auto p-6 text-center text-xl leading-snug font-bold ${colour}`}>
      {icon && <Icon name={icon} className="size-16 stroke-[1.8]" />}
      {children}
    </div>
  );
}

/** Window with the screen of one student (4.4.5, 4.4.6); it can turn to the others of the room. */
export function ViewPage({ first, control: wish }: { first: string; control: boolean }) {
  const { snapshot, lockText, run, notify } = useStore();
  const notices = useNotices();
  const [agentPk, setAgentPk] = useState(first);
  /** Grows when the stream is opened again. */
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<"opening" | "open" | "lost">("opening");
  /** Stays until the picture is back. */
  const [error, setError] = useState<string>();
  /** The first picture of this computer has come. */
  const [seen, setSeen] = useState(false);
  /** The mouse and the keyboard go to the student's computer. */
  const [control, setControl] = useState<InputMode>("none");
  const [starting, setStarting] = useState(false);
  const steers = useRef(false);
  steers.current = control !== "none";
  /** The control ended together with the picture. */
  const [cut, setCut] = useState(false);
  const [seating, setSeating] = useState<api.Seating>();
  const controls = useRef(0);
  const [full, setFull] = useState(false);
  const [launchers, setLaunchers] = useState<api.LauncherInfo[]>();
  /** "Control" was pressed in the room; it waits for the picture. */
  const [asked, setAsked] = useState(wish);

  useEffect(() => {
    const stop = api.onRoomState((snapshot) => useStore.setState({ snapshot }));
    void run(async () => {
      const settings = await api.settingsGet();
      setLang(settings.lang);
      // The room is the one of the main window.
      useStore.setState({ settings, snapshot: await api.roomState() });
    });
    return () => void stop.then((f) => f());
  }, [run]);

  useEffect(() => {
    const stop = api.onControlAsked(() => setAsked(true));
    return () => void stop.then((f) => f());
  }, []);

  // A new function opens the stream again.
  const source = useMemo<TileSource>(
    () => (push) => {
      let active = true;
      const end = (code: string) => {
        if (!active) return;
        setState("lost");
        setError(code);
        // Nobody controls a computer without seeing it.
        controls.current++;
        if (steers.current) setCut(true);
        setControl("none");
        void api.inputStop(agentPk);
      };
      const show = (buffer: Parameters<typeof push>[0]) => {
        if (!active) return;
        setSeen(true);
        push(buffer);
      };
      api.viewOpen(agentPk, show, end).then(
        () => {
          if (!active) return;
          setState((s) => (s === "opening" ? "open" : s));
          setError(undefined);
          setCut(false);
        },
        (e: unknown) => end(api.toAppError(e).code),
      );
      return () => {
        active = false;
      };
    },
    [agentPk, attempt],
  );
  const refresh = useCallback(() => void api.viewRefresh(agentPk), [agentPk]);
  const reopen = () => {
    setState("opening");
    setAttempt((n) => n + 1);
  };

  const pcs = snapshot?.pcs ?? [];
  const pc = pcs.find((p) => p.agent_pk === agentPk);
  const mine = snapshot?.lesson?.mine === true;
  const tries = useRef(0);
  useEffect(() => {
    if (state === "open") tries.current = 0;
    // Out of the room there is nothing to see; the picture comes back with the room.
    if (state !== "lost" || (error === "no_lesson" && !mine)) return;
    const timer = setTimeout(reopen, Math.min(AGAIN_MS * 2 ** tries.current++, AGAIN_MAX_MS));
    return () => clearTimeout(timer);
  }, [state, error, mine]);

  const send = useMemo(() => api.inputSender(agentPk), [agentPk]);
  const steer = (mode: InputMode) => {
    const mine = ++controls.current;
    setControl("none");
    if (mode === "none") return void run(() => api.inputStop(agentPk));
    const end = () => {
      if (mine !== controls.current) return;
      setControl("none");
      notify(t("control.ended"));
    };
    setStarting(true);
    void run(async () => {
      // A locked screen cannot be worked on.
      if (pc?.locked) reportResults(await api.lockSet([agentPk], { on: false, text: "" }), nameOf);
      await api.inputStart(agentPk, mode, end);
      // The picture ended meanwhile.
      if (mine !== controls.current) return api.inputStop(agentPk);
      setControl(mode);
    }).then(() => setStarting(false));
  };
  useEffect(() => {
    if (!asked || !mine || starting || state === "opening") return;
    setAsked(false);
    if (state === "open" && control === "none") steer("shared");
  });

  const nameOf = (pk: string) => pcs.find((p) => p.agent_pk === pk)?.pc_name ?? pk;
  const act = (action: () => Promise<api.ActionResult[]>, tell?: (count: number) => string) =>
    run(async () => {
      const results = await action();
      reportResults(results, nameOf);
      if (tell && results.some((r) => r.error === null)) notify(tell(1));
    });

  // The student sees the lock or the screen of the teacher now: there is nothing to control.
  const watches = pc?.watches === true && snapshot?.demo?.mode === "full";
  const covered = pc?.locked === true || watches;
  const was = useRef(covered);
  useEffect(() => {
    if (covered && !was.current && control !== "none") steer("none");
    was.current = covered;
  });

  const others = pcs.filter((p) => p.in_lesson || p.agent_pk === agentPk);
  const at = others.findIndex((p) => p.agent_pk === agentPk);
  const beside = (step: number) => (others.length > 1 ? others[(at + step + others.length) % others.length] : undefined);
  const turning = useRef(false);
  const turn = async (to: api.PcInfo) => {
    if (turning.current) return;
    turning.current = true;
    await run(async () => {
      const only = (has: (p: api.PcInfo) => boolean) => pc !== undefined && has(pc) && pcs.filter(has).length === 1;
      // What was only for this student must not go on unseen.
      if (only((p) => p.hears)) await micStop();
      if (only((p) => p.watches)) await api.demoStop();
      controls.current++;
      setControl("none");
      setAsked(false);
      if (!(await api.viewTurn(to.agent_pk))) return;
      history.replaceState(null, "", `#${to.agent_pk}`);
      setAgentPk(to.agent_pk);
      setSeen(false);
      setError(undefined);
      setCut(false);
      setState("opening");
      tries.current = 0;
    });
    turning.current = false;
  };

  const goFull = useCallback(
    (on: boolean) =>
      void run(async () => {
        await api.windowFull(on);
        setFull(on);
      }),
    [run],
  );
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      // While the computer is controlled its picture takes the key.
      if (e.key !== "F11" || e.defaultPrevented) return;
      e.preventDefault();
      goFull(!full);
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [full, goFull]);

  const room = snapshot?.room_id;
  const loadLaunchers = () => {
    if (room !== undefined) void run(async () => setLaunchers(await api.launchersGet(room)));
  };

  const name = pc?.student?.name ?? pc?.pc_name ?? "";
  const label = (p: api.PcInfo) => p.student?.name ?? p.pc_name;
  const on = control !== "none";
  const step = (to: api.PcInfo | undefined, back: boolean) => {
    const text = to && t(back ? "view.prev" : "view.next", { name: label(to) });
    return (
      <button
        type="button"
        aria-label={text}
        title={text}
        disabled={!to}
        onClick={() => to && void turn(to)}
        className={`flex h-10 items-center gap-1.5 rounded-md px-2 text-[0.9375rem] hover:bg-sunk disabled:pointer-events-none disabled:opacity-45 ${back ? "" : "flex-row-reverse"}`}
      >
        <Icon name={back ? "left" : "right"} className="size-5.5" />
        <span className={`w-37.5 truncate max-[54rem]:hidden ${back ? "text-left" : "text-right"}`}>{to && label(to)}</span>
      </button>
    );
  };
  return (
    <div className="flex h-full flex-col bg-ground">
      <header className="relative z-5">
        <Ground key={String(on)} colour={on ? "bg-sun" : "bg-sunk"} />
        <div className="relative flex min-h-16.5 items-center gap-4 py-2 pr-3.5 pl-3">
          <IconButton icon="back" label={t("nav.to_room")} className="[&>svg]:size-6" onClick={() => void run(api.windowClose)} />
          <div className="-ml-1.5 max-w-75 min-w-0 max-[74rem]:max-w-37.5">
            <h1 title={name} className="truncate text-[1.1875rem] leading-tight font-extrabold">{name}</h1>
            {pc?.student && <div className="truncate text-sm leading-tight">{pc.pc_name}</div>}
          </div>
          <div role="group" aria-label={t("view.control")} className="flex shrink-0 gap-0.5 rounded-md bg-ink/10 p-0.75">
            {MODES.map(([mode, icon]) => {
              const text = t(mode === "none" ? "control.watch" : `control.${mode}`);
              return (
                <button
                  key={mode}
                  type="button"
                  aria-pressed={control === mode}
                  aria-label={text}
                  title={t(mode === "none" ? "control.watch_help" : `control.${mode}_help`)}
                  disabled={!mine || starting || state !== "open"}
                  onClick={() => control !== mode && steer(mode)}
                  className={`group/way flex h-11 items-center gap-2.25 rounded-lg px-3.5 font-extrabold whitespace-nowrap transition-colors hover:bg-ink/8 disabled:pointer-events-none disabled:opacity-45 aria-pressed:bg-ink ${mode === "none" ? "aria-pressed:text-white" : "aria-pressed:text-sun"}`}
                >
                  <Icon name={icon} />
                  <span className="max-[60rem]:group-aria-[pressed=false]/way:hidden">{text}</span>
                </button>
              );
            })}
          </div>
          <div className="ml-auto flex shrink-0 items-center gap-2.5">
            {pc && pc.hand_ms !== null && (
              <span
                role="img"
                aria-label={t("hand.notice", { name })}
                title={t("hand.notice", { name })}
                className="flex size-10 items-center justify-center rounded-md border-[1.5px] border-ink bg-sun"
              >
                <Icon name="hand" className="size-6" />
              </span>
            )}
            {full && snapshot?.audio && pc?.hears && (
              <Button kind="on" small icon="mic" title={t("audio.stop")} aria-label={t("audio.stop")} onClick={() => void run(micStop)}>
                <MicLevel />
                <span className="max-[74rem]:hidden">{t("band.mic_off")}</span>
              </Button>
            )}
            {full && (
              <Button kind="secondary" small icon="small" title={`${t("view.full_off")} (F11)`} aria-label={t("view.full_off")} onClick={() => goFull(false)}>
                <span className="max-[74rem]:hidden">{t("view.small")}</span>
              </Button>
            )}
          </div>
        </div>
      </header>
      <MicStrip />
      <div className="flex min-h-0 flex-1">
        {!full && snapshot && (
          <Rail
            key={agentPk}
            watched
            snapshot={snapshot}
            chosen={pc ? [pc] : []}
            launchers={launchers}
            onLaunchers={loadLaunchers}
            send={act}
          />
        )}
        <main className="flex min-w-0 flex-1 flex-col">
          <div className={`min-h-0 flex-1 ${full ? "bg-black" : "p-3.5"}`}>
            <TileCanvas
              key={agentPk}
              source={source}
              onNeedRefresh={refresh}
              onInput={on ? send : undefined}
              className={`bg-[#0b0b0e] transition-shadow duration-200 ${on ? "shadow-[0_0_0_5px_var(--color-sun)]" : ""}`}
            >
              {error !== undefined ? (
                <Cover colour="dark bg-[#0b0b0e] text-white" icon={error === "view_no_user" ? "person" : "wifi"}>
                  <p role="alert" className="max-w-[24em]">
                    {pc && GONE.includes(error) ? t("view.gone", { pc: pc.pc_name }) : errorText(error)} {cut && t("view.cut")}
                  </p>
                  {error === "view_no_user" && mine && room !== undefined ? (
                    <Button kind="on" onClick={() => void run(async () => setSeating(await api.seatsGet(room)))}>{t("student.assign")}</Button>
                  ) : (
                    <Button kind="on" icon="refresh" disabled={state === "opening"} onClick={reopen}>{t("view.retry")}</Button>
                  )}
                </Cover>
              ) : pc?.locked ? (
                <Cover colour="bg-sun text-ink" icon="lock">
                  <p className="max-w-[24em]">
                    {lockText === null ? t("view.locked") : t("view.locked_says", { text: lockText })}
                  </p>
                  <Button icon="unlock" disabled={!mine} onClick={() => void act(() => api.lockSet([agentPk], { on: false, text: "" }))}>
                    {t("rail.unlock")}
                  </Button>
                </Cover>
              ) : watches ? (
                <Cover colour="dark bg-link text-white" icon="show">
                  <p className="max-w-[24em]">{t("view.watches", { name })}</p>
                  <Button kind="on" onClick={() => void run(api.demoStop)}>{t("demo.stop")}</Button>
                </Cover>
              ) : (
                !seen && (
                  <Cover colour="dark bg-[#0b0b0e] text-white">
                    <span aria-hidden className="flex gap-2">
                      {[0, 1, 2].map((i) => (
                        <span key={i} className="h-5.75 w-8.5 animate-pulse rounded-sm bg-white" style={{ animationDelay: `${i * 220}ms` }} />
                      ))}
                    </span>
                    <p role="status">{t("view.wait")}</p>
                  </Cover>
                )
              )}
            </TileCanvas>
          </div>
          {!full && (
            <footer className="flex min-h-15.5 items-center gap-3.5 border-t-[1.5px] border-ink bg-white px-3.5 py-2 font-bold">
              <div role="group" aria-label={t("view.others")} className="flex items-center gap-0.5">
                {step(beside(-1), true)}
                <span className="min-w-15.5 text-center text-[0.9375rem] font-medium text-muted tabular-nums">
                  {at + 1} / {others.length}
                </span>
                {step(beside(1), false)}
              </div>
              <Button kind="secondary" small icon="full" title={`${t("view.full")} (F11)`} aria-label={t("view.full")} className="ml-auto" onClick={() => goFull(true)}>
                <span className="max-[54rem]:hidden">{t("view.full")}</span>
              </Button>
            </footer>
          )}
        </main>
      </div>
      {seating && pc && (
        <AssignModal
          pc={pc}
          seating={seating}
          cls={snapshot?.lesson?.class ?? null}
          onAssign={(id) => {
            setSeating(undefined);
            void act(() => api.studentAssign(agentPk, id), () => t("student.marked"));
          }}
          onClose={() => setSeating(undefined)}
        />
      )}
      <Toasts items={notices} onDone={hideNotice} />
    </div>
  );
}
