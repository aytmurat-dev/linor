import { Button, errorText, setLang, t, TileCanvas, Toast, type TileSource } from "@linor/ui-kit";
import type { InputMode } from "@linor/proto";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as api from "../api";
import { LockModal, MessageModal } from "../components/ActionModals";
import { OnAir } from "../components/OnAir";
import { reportResults, useStore } from "../store";

const MODES = ["shared", "exclusive"] as const;
const PRESETS: api.Preset[] = ["economy", "fast", "sharp"];

/** Window with the screen of one computer (4.4.5, 4.4.6). */
export function ViewPage({ agentPk }: { agentPk: string }) {
  const { snapshot, notice, run, notify } = useStore();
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
  const hideNotice = useCallback(() => useStore.setState({ notice: null }), []);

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

  return (
    <div className="flex h-full flex-col">
      <OnAir />
      <div role="toolbar" className="flex flex-wrap items-center gap-2 border-b border-line bg-white px-3 py-2">
        <h1 className="mr-2 min-w-0 truncate text-base font-semibold">{pc?.pc_name}</h1>
        <div role="group" aria-label={t("view.quality")} className="flex">
          {PRESETS.map((name) => (
            <button
              key={name}
              type="button"
              aria-pressed={preset === name}
              // Two streams at once would overtake each other.
              disabled={state === "opening"}
              onClick={() => preset !== name && reopen(name)}
              className="border border-line bg-white px-3 py-1.5 -ml-px first:ml-0 first:rounded-l-md last:rounded-r-md hover:bg-ground aria-pressed:bg-accent/10 aria-pressed:font-medium"
            >
              {t(`view.${name}`)}
            </button>
          ))}
        </div>
        <Button kind="secondary" disabled={state !== "open"} onClick={refresh}>
          {t("view.refresh")}
        </Button>
        {pc?.locked === true ? (
          <Button
            kind="secondary"
            disabled={!mine}
            onClick={() => act(() => api.lockSet([agentPk], { on: false, text: "" }))}
          >
            {t("room.unlock")}
          </Button>
        ) : (
          <Button kind="secondary" disabled={!mine} onClick={() => setDialog("lock")}>
            {t("room.lock")}
          </Button>
        )}
        <Button kind="secondary" disabled={!mine} onClick={() => setDialog("message")}>
          {t("room.message")}
        </Button>
        <div role="group" className="flex gap-2">
          {MODES.map((mode) => (
            <Button
              key={mode}
              kind={control === mode ? "danger" : "secondary"}
              aria-pressed={control === mode}
              title={t(`control.${mode}_help`)}
              disabled={!mine || starting || state !== "open"}
              onClick={() => steer(control === mode ? "none" : mode)}
            >
              {t(`control.${mode}`)}
            </Button>
          ))}
        </div>
        {control !== "none" && <span role="status" className="text-danger">{t("control.on")}</span>}
        {pc?.locked === true && <span className="text-accent">{t("pc.locked")}</span>}
      </div>
      <main className="min-h-0 flex-1 bg-black">
        {error === undefined ? (
          <TileCanvas source={source} onNeedRefresh={refresh} onInput={control === "none" ? undefined : send} />
        ) : (
          <div role="alert" className="flex h-full flex-col items-center justify-center gap-4 text-white">
            <p>{errorText(error)}</p>
            <Button onClick={() => reopen(preset)}>{t("view.retry")}</Button>
          </div>
        )}
      </main>
      {dialog === "lock" && (
        <LockModal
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
      {notice && <Toast key={notice.id} text={notice.text} kind={notice.kind} onDone={hideNotice} />}
    </div>
  );
}
