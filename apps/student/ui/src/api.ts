//! The only place that talks to the backend.
import type { LoginStudent, UiConfig } from "@linor/proto";
import type { TileBuffer, TileSource } from "@linor/ui-kit";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

export interface Message {
  /** Grows with every message, so an equal text still restarts the timer. */
  seq: number;
  text: string;
  duration_s: number;
  /** The message is about a file in this folder. */
  folder: string | null;
}

/** What the agent wants to know from the person at the computer. */
export type Asked =
  | { kind: "login"; classes: string[]; students: LoginStudent[] }
  | { kind: "confirm"; student_id: string; name: string };

/** A question of the teacher. */
export interface Poll {
  poll_id: string;
  question: string;
  options: string[];
  ends_ms: number;
}

export interface UiInfo {
  version: string;
  config: UiConfig | null;
  message: Message | null;
  asked: Asked | null;
  poll: Poll | null;
}

/** Name of the window this page runs in: `about`, `msg`, `pending`, `demo`, `login`, `assign`, `poll` or `audio`. */
export const windowLabel = (): string => getCurrentWindow().label;
export const getInfo = (): Promise<UiInfo> => invoke("ui_info");
/** Closes the message window, unless a newer message has replaced this one. */
export const closeMessage = (seq: number): Promise<void> => invoke("close_message", { seq });
/** Opens the folder of the shown message. */
export const openFolder = (): void => void invoke("open_folder");
/** Rejects with the code of the reason. */
export const loginTry = (studentId: string, pin: string): Promise<void> =>
  invoke("login_try", { studentId, pin });
export const loginConfirm = (ok: boolean): void => void invoke("login_confirm", { ok });
export const pollAnswer = (pollId: string, option: number): void => void invoke("poll_answer", { pollId, option });
/** Called after every change of the configuration or the message. */
export const onChanged = (handler: () => void): Promise<UnlistenFn> => listen("changed", handler);
/** Pictures of the demonstration. The newest caller gets them. */
export const demoSource: TileSource = (push) => {
  void invoke("demo_open", { channel: new Channel(push) });
  return () => undefined;
};
/** Opus packets of the teacher's voice. */
export const audioOpen = (push: (packet: TileBuffer) => void): void =>
  void invoke("audio_open", { channel: new Channel(push) });
export const refreshDemo = (): void => void invoke("demo_refresh");
