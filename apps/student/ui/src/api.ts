//! The only place that talks to the backend.
import type { LoginStudent, Poll, UiConfig } from "@linor/proto";
import type { TileSource } from "@linor/ui-kit";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

export interface Message {
  /** Grows with every message, so an equal text still restarts the timer. */
  seq: number;
  text: string;
  duration_s: number;
  /** It has a folder to open. */
  open: boolean;
}

export interface LoginList {
  classes: string[];
  students: LoginStudent[];
}

export type ShownPoll = Poll & { left_ms: number };

export interface UiInfo {
  version: string;
  config: UiConfig | null;
  message: Message | null;
  /** Only in the login window. */
  login: LoginList | null;
  /** Name of the student in the question of the teacher. */
  assign: string | null;
  poll: ShownPoll | null;
}

/** Name of the window this page runs in: `about`, `msg`, `pending`, `demo`,
 * `login`, `assign` or `poll`. */
export const windowLabel = (): string => getCurrentWindow().label;
export const getInfo = (): Promise<UiInfo> => invoke("ui_info");
/** Closes the message window, unless a newer message has replaced this one. */
export const closeMessage = (seq: number): Promise<void> => invoke("close_message", { seq });
/** Opens the folder of the current message. */
export const openFolder = (): Promise<void> => invoke("open_folder");
/** Fails with `wrong_pin`, `locked` or another code. */
export const tryLogin = (studentId: string, pin: string): Promise<void> =>
  invoke("login_try", { studentId, pin });
export const confirmLogin = (ok: boolean): Promise<void> => invoke("login_confirm", { ok });
/** `null`: the time is over. */
export const answerPoll = (pollId: string, option: number | null): Promise<void> =>
  invoke("poll_answer", { pollId, option });
/** Called after every change of the state. */
export const onChanged = (handler: () => void): Promise<UnlistenFn> => listen("changed", handler);
/** Pictures of the demonstration. The newest caller gets them. */
export const demoSource: TileSource = (push) => {
  void invoke("demo_open", { channel: new Channel(push) });
  return () => undefined;
};
export const refreshDemo = (): void => void invoke("demo_refresh");
