import { Button, errorText, Icon, setLang, t, TileCanvas, Toasts, type TileSource } from "@linor/ui-kit";
import type { InputMode } from "@linor/proto";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as api from "../api";
import { LockModal, MessageModal } from "../components/ActionModals";
import { OnAir } from "../components/OnAir";
import { hideNotice, reportResults, useNotices, useStore } from "../store";

const MODES = ["shared", "exclusive"] as const;
const PRESETS: api.Preset[] = ["economy", "fast", "sharp"];

/** Window with the screen of one computer (4.4.5, 4.4.6). */
export function ViewPage({ agentPk }: { agentPk: string }) {
  const { snapshot, run, notify } = useStore();
  const notices = useNotices();
  /** Known when the way to the computer is known. */
  const [preset, setPreset] = useState<api.Preset>();
  /** Grows when the stream is opened again. */
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<"opening" | "open" | { error: string }>("opening");
  /** The mouse and the keyboard go to the student's computer. */
  const [control, setControl] = useState<InputMode>("none");
  const [starting, setStarting] = useState(false);
  const controls = useRef(0);
  const [dialog, setDialog] = useState<"lock" | "message">();
  /** "Control" was pressed in the room; it waits for the picture. */
  const [asked, setAsked] = useState(() => location.hash === "#control");

  useEffect(() => {
    const stop = api.onRoomState((snapshot) => useStore.setState({ snapshot }));
    void run(async () => {
      const settings = await api.settingsGet();
      setLang(settings.lang);
      // The room is the one of the main window.
      const snapshot = await api.roomState();
      useStore.setState({ settings, snapshot });
      const path = snapshot?.pcs.find((p) => p.agent_pk === agentPk)?.path;
      setPreset(path === "net" ? "economy" : "fast");
    }).then((ok) => ok || setPreset("fast"));
    return () => void stop.then((f) => f());
  }, [run, agentPk]);

  useEffect(() => {
    const stop = api.onControlAsked(() => setAsked(true));
    return () => void stop.then((f) => f());
  }, []);

  // A new function opens the stream again.
  const source = useMemo<TileSource>(
    () => (push) => {
      if (preset === undefined) return () => undefined;
      let active = true;
      const end = (error: string) => {
        if (!active) return;
        setState({ error });
        // Nobody controls a computer without seeing it.
        controls.current++;
        setControl("none");
        void api.inputStop(agentPk);
      };
      api.viewOpen(agentPk, preset, push, end).then(
        () => active && setState((s) => (s === "opening" ? "open" : s)),
        (e: unknown) => end(api.toAppError(e).code),
      );
      return () => {
        active = false;
      };
    },
    [agentPk, preset, attempt],
  );
  const refresh = useCallback(() => void api.viewRefresh(agentPk), [agentPk]);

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
      await api.inputStart(agentPk, mode, end);
      // The picture ended meanwhile.
      if (mine !== controls.current) return api.inputStop(agentPk);
      setControl(mode);
    }).then(() => setStarting(false));
  };

  const reopen = (next: api.Preset | undefined) => {
    setState("opening");
    setPreset(next);
    setAttempt((n) => n + 1);
  };
  const pc = snapshot?.pcs.find((p) => p.agent_pk === agentPk);
  const mine = snapshot?.lesson?.mine === true;
  const act = (action: () => Promise<api.ActionResult[]>) => {
    setDialog(undefined);
    void run(async () => reportResults(await action(), () => pc?.pc_name ?? agentPk));
  };
  const error = typeof state === "object" ? state.error : undefined;
  useEffect(() => {
    if (!asked || !mine || starting || state === "opening") return;
    setAsked(false);
    if (state === "open" && control === "none") steer("shared");
  });

  return (
    <div className="flex h-full flex-col">
      <OnAir />
      <div role="toolbar" className="dark flex flex-wrap items-center gap-x-4 gap-y-2 bg-ink px-5 py-3 text-white">
        <h1 className="min-w-0 truncate text-lg leading-tight font-extrabold">
          {pc?.student?.name ?? pc?.pc_name}
          {pc?.student && <span className="block text-sm font-normal opacity-75">{pc.pc_name}</span>}
        </h1>
        <div role="group" aria-label={t("view.control")} className="flex flex-wrap rounded-md bg-white/15 p-0.5">
          {(["none", ...MODES] as const).map((mode) => (
            <button
              key={mode}
              type="button"
              aria-pressed={control === mode}
              title={mode === "none" ? undefined : t(`control.${mode}_help`)}
              disabled={!mine || starting || state !== "open"}
              onClick={() => control !== mode && steer(mode)}
              className="flex min-h-10 items-center gap-2 rounded-lg px-3.5 text-[0.9375rem] font-bold hover:bg-white/15 disabled:pointer-events-none disabled:opacity-45 aria-pressed:bg-white aria-pressed:text-ink"
            >
              <Icon name={mode === "none" ? "eye" : mode === "shared" ? "cursor" : "lock"} className="size-4.5" />
              {t(mode === "none" ? "control.watch" : `control.${mode}`)}
            </button>
          ))}
        </div>
        <span role="status" className={`min-w-0 flex-1 basis-60 text-sm ${control === "none" ? "opacity-80" : "font-bold text-sun"}`}>
          {t(control === "none" ? "control.watching" : "control.on")}
          {pc?.locked === true && `. ${t("pc.locked")}`}
        </span>
        <div className="flex flex-wrap items-center gap-2">
          <div role="group" aria-label={t("view.quality")} className="flex rounded-md bg-white/15 p-0.5">
            {PRESETS.map((name) => (
              <button
                key={name}
                type="button"
                aria-pressed={preset === name}
                // Two streams at once would overtake each other.
                disabled={state === "opening"}
                onClick={() => preset !== name && reopen(name)}
                className="min-h-9 rounded-lg px-3 text-sm font-bold hover:bg-white/15 disabled:pointer-events-none disabled:opacity-45 aria-pressed:bg-white aria-pressed:text-ink"
              >
                {t(`view.${name}`)}
              </button>
            ))}
          </div>
          <Button kind="on" small icon="refresh" disabled={state !== "open"} onClick={refresh}>
            {t("view.refresh")}
          </Button>
          <Button kind="on" small icon="message" disabled={!mine} onClick={() => setDialog("message")}>
            {t("room.message")}
          </Button>
          {pc?.locked === true ? (
            <Button
              kind="on"
              small
              icon="unlock"
              disabled={!mine}
              onClick={() => act(() => api.lockSet([agentPk], { on: false, text: "" }))}
            >
              {t("room.unlock")}
            </Button>
          ) : (
            <Button kind="on" small icon="lock" disabled={!mine} onClick={() => setDialog("lock")}>
              {t("room.lock")}
            </Button>
          )}
        </div>
      </div>
      <main className="min-h-0 flex-1 bg-black">
        {error === undefined ? (
          <TileCanvas source={source} onNeedRefresh={refresh} onInput={control === "none" ? undefined : send} />
        ) : (
          <div role="alert" className="dark flex h-full flex-col items-center justify-center gap-4 text-center text-lg text-white">
            <Icon name="wifi" className="size-10" />
            <p>{errorText(error)}</p>
            <Button kind="on" icon="refresh" onClick={() => reopen(preset)}>{t("view.retry")}</Button>
          </div>
        )}
      </main>
      {dialog === "lock" && (
        <LockModal
          text={null}
          onSend={(text) => act(() => api.lockSet([agentPk], { on: true, text }))}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog === "message" && (
        <MessageModal
          onSend={(text, duration) => act(() => api.msgSend([agentPk], text, duration))}
          onClose={() => setDialog(undefined)}
        />
      )}
      <Toasts items={notices} onDone={hideNotice} />
    </div>
  );
}
