//! The only place that talks to the backend.
import type { UiConfig } from "@linor/proto";
import type { TileSource } from "@linor/ui-kit";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

export interface Message {
  /** Grows with every message, so an equal text still restarts the timer. */
  seq: number;
  text: string;
  duration_s: number;
}

export interface UiInfo {
  version: string;
  config: UiConfig | null;
  message: Message | null;
}

/** Name of the window this page runs in: `about`, `msg`, `pending` or `demo`. */
export const windowLabel = (): string => getCurrentWindow().label;
export const getInfo = (): Promise<UiInfo> => invoke("ui_info");
/** Closes the message window, unless a newer message has replaced this one. */
export const closeMessage = (seq: number): Promise<void> => invoke("close_message", { seq });
/** Called after every change of the configuration or the message. */
export const onChanged = (handler: () => void): Promise<UnlistenFn> => listen("changed", handler);
/** Pictures of the demonstration. The newest caller gets them. */
export const demoSource: TileSource = (push) => {
  void invoke("demo_open", { channel: new Channel(push) });
  return () => undefined;
};
export const refreshDemo = (): void => void invoke("demo_refresh");
