//! The only place that talks to the backend.
import type { DemoMode, InstallState, LoginStudent, TrayState, UiConfig } from "@linor/proto";
import type { TileBuffer, TileSource } from "@linor/ui-kit";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

export interface Message {
  /** Grows with every message, so an equal text still restarts the timer. */
  seq: number;
  text: string;
  /** 0: until the student closes it. */
  duration_s: number;
  teacher: string;
}

/** Anything else the student has to know: a text of `NoticeView`. */
export interface Notice {
  seq: number;
  code: string;
  params: Record<string, string>;
  duration_s: number;
  /** The end of the countdown. */
  ends_ms: number | null;
  /** The notice is about files in this folder. */
  folder: string | null;
}

/** What the agent wants to know from the person at the computer. */
export type Asked =
  | { kind: "login"; classes: string[]; students: LoginStudent[]; hello: string | null }
  | { kind: "confirm"; student_id: string; name: string }
  | { kind: "told"; name: string };

/** A question of the teacher. */
export interface Poll {
  poll_id: string;
  question: string;
  options: string[];
  ends_ms: number;
  /** `over`: without an answer; `lost`: the agent is gone. */
  state: "open" | "sent" | "over" | "lost";
  /** What the student has chosen. */
  answer: number | null;
}

/** The request to install a program (12.2). */
export interface Install extends InstallState {
  /** The end of `left_s`. */
  ends_ms: number;
}

export interface UiInfo {
  version: string;
  config: UiConfig | null;
  tray: TrayState;
  /** Whose lesson it is; empty without one. */
  teacher: string;
  /** Name of the present student. */
  student: string | null;
  /** The student calls the teacher. */
  hand: boolean;
  message: Message | null;
  notice: Notice | null;
  asked: Asked | null;
  poll: Poll | null;
  install: Install | null;
  /** Name of the installer that goes to the agent now. */
  sending: string | null;
  demo: DemoMode | null;
  /** The teacher speaks. */
  voice: boolean;
}

/** Name of the window this page runs in: `about`, `msg`, `notice`, `pending`, `demo`, `login`, `assign`, `poll`, `install`, `menu`, `control` or `audio`. */
export const windowLabel = (): string => getCurrentWindow().label;
export const getInfo = (): Promise<UiInfo> => invoke("ui_info");
/** Closes the message window, unless a newer message has replaced this one. */
export const closeMessage = (seq: number): Promise<void> => invoke("close_message", { seq });
/** Shows the next notice, or closes the window. */
export const closeNotice = (seq: number): void => void invoke("close_notice", { seq });
/** Opens the folder of the shown notice. */
export const openFolder = (): void => void invoke("open_folder");
/** Rejects with the code of the reason and, for `locked`, the seconds: `locked 57`. */
export const loginTry = (studentId: string, pin: string): Promise<void> =>
  invoke("login_try", { studentId, pin });
export const loginConfirm = (ok: boolean): void => void invoke("login_confirm", { ok });
export const pollAnswer = (pollId: string, option: number): void => void invoke("poll_answer", { pollId, option });
/** Closes the window of a question that is not open any more. */
export const pollClose = (pollId: string): void => void invoke("poll_close", { pollId });
/** Lets the student choose an installer and sends it. Rejects like `loginTry`: `pause 40`. */
export const installAsk = (): Promise<void> => invoke("install_ask");
/** Rejects with a code; `wrong_code 3`: so many attempts are left. */
export const installCode = (code: string): Promise<void> => invoke("install_code", { code });
export const installCancel = (): void => void invoke("install_cancel");
/** The request goes on without the window. */
export const installClose = (): void => void invoke("install_close");
export type MenuItem = "hand" | "demo" | "submit" | "install" | "about" | "logout" | "close";
/** Closes the menu and does what was chosen. */
export const menuDo = (item: MenuItem): void => void invoke("menu_do", { item });
/** Gives the window of the menu its height and shows it. */
export const menuFit = (height: number): void => void invoke("menu_fit", { height });
/** Shows the frame round the screen, which is ready. */
export const controlShow = (): void => void invoke("control_show");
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
