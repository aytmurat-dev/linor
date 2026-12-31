import { errorText, setLang, t, type ToastItem } from "@linor/ui-kit";
import { create } from "zustand";
import * as api from "./api";
import type { TileLook } from "./components/PcCard";
import { micStart } from "./mic";
import { busyText, dateText, personText } from "./text";

/** How the screens of the room are looked at; stays while the application runs. */
export interface Look extends TileLook {
  /** All of them fit into the window; else each is `zoom` pixels wide. */
  fit: boolean;
  zoom: number;
  sort: "seat" | "az" | "za";
}

/** The first seven are about the chosen room; `quiz` and `exam` are two halves of one section. */
export type Page = "room" | "seats" | "web" | "apps" | "quiz" | "exam" | "files" | "history" | "admin" | "settings";

interface Store {
  status: api.Status | null;
  settings: api.Settings;
  rooms: api.Room[];
  adminUnlocked: boolean;
  snapshot: api.RoomSnapshot | null;
  selectedRoom: string | null;
  /** The teacher has gone out of a room since the start. */
  leftRoom: boolean;
  /** A page on the way into a room is open; it has a head of its own. */
  entering: boolean;
  page: Page;
  /** Chosen computers of the room. */
  selection: string[];
  look: Look;
  /** What the locked screens say. Null: this window has not locked them. */
  lockText: string | null;
  /** While "everything is closed" is chosen: the allowed sites that it took off the list. */
  keptSites: string[] | null;
  /** Set while the password is asked. */
  unlocking: { done: () => void; cancelled: () => void } | null;
  closeAsked: boolean;
  /** An administrator who has taken the room away. */
  takenBy: string | null;
  /** Whom the microphone was for when it stopped by itself. */
  micLost: api.Targets | null;
  notice: ToastItem | null;
  /** An error that `notice` has replaced; it stays until somebody closes it. */
  failure: ToastItem | null;
  /** New PINs. They stay when the administration section locks itself: nothing else has them. */
  pins: api.PinCard[] | null;
  /** Computers where a student asks to install a program. */
  installAsks: number;

  refresh: () => Promise<void>;
  selectRoom: (roomId: string) => Promise<void>;
  /** Gives the room back: the computers return to the rules of the administrator. */
  leaveRoom: () => Promise<void>;
  /** Forgets a lesson that broke off on an earlier day and begins like a new start. */
  dropLesson: () => Promise<void>;
  openPage: (page: Page) => void;
  notify: (text: string, kind?: ToastItem["kind"], action?: ToastItem["action"]) => void;
  /**
   * Runs a command and shows its error. When the administration section is closed, asks for
   * the password and tries once more. Returns true on success.
   */
  run: (action: () => Promise<void>) => Promise<boolean>;
}

export const examRuns = (snapshot: api.RoomSnapshot | null): boolean => snapshot?.exam?.ended_ms === null;

/** What an interrupted lesson needs: an answer, nothing, or its end. Null: none was interrupted. */
export function resume({ lesson, layer, exam }: api.RoomSnapshot): "ask" | "go_on" | "drop" | null {
  if (!lesson?.asks) return null;
  const now = Date.now();
  if (exam?.ended_ms === null && exam.ends_ms > now) return "ask";
  // Yesterday's lesson must not lock today's students.
  if (dateText(lesson.asks.at_ms) !== dateText(now)) return "drop";
  return lesson.asks.locked > 0 || layer !== null ? "ask" : "go_on";
}

/** What does not go with the teacher to another room. */
const FRESH = { selection: [], lockText: null, keptSites: null, takenBy: null, micLost: null };

export const useStore = create<Store>()((set, get) => ({
  status: null,
  settings: { lang: "uz-Latn", my_name: "", demo_mbps: null, net_mbps: null },
  rooms: [],
  adminUnlocked: false,
  snapshot: null,
  selectedRoom: null,
  leftRoom: false,
  entering: false,
  page: "room",
  selection: [],
  look: { fit: true, zoom: 180, sort: "seat", app: true, site: true, lens: false },
  lockText: null,
  keptSites: null,
  unlocking: null,
  closeAsked: false,
  takenBy: null,
  micLost: null,
  notice: null,
  failure: null,
  pins: null,
  installAsks: 0,

  refresh: async () => {
    const [status, rooms, settings] = await Promise.all([
      api.appStatus(),
      api.roomList(),
      api.settingsGet(),
    ]);
    setLang(settings.lang);
    set({ status, rooms, settings, adminUnlocked: status.admin_unlocked });
    const { selectedRoom, selectRoom } = get();
    if (!rooms.some((r) => r.room_id === selectedRoom)) {
      // An interrupted lesson has chosen its room already. Whoever opens a room takes it, so the
      // application opens one by itself only when there is no other.
      const chosen = await api.roomState();
      const only = rooms.length === 1 && !get().leftRoom ? rooms[0] : undefined;
      const first = rooms.find((r) => r.room_id === chosen?.room_id) ?? only;
      if (first) await selectRoom(first.room_id);
      else set({ selectedRoom: null, snapshot: null });
    }
  },

  selectRoom: async (roomId) => {
    const { selectedRoom, snapshot, leaveRoom } = get();
    // A running exam is not ended by a click: the change of the room is refused then.
    if (selectedRoom !== null && selectedRoom !== roomId && !examRuns(snapshot)) await leaveRoom();
    await api.roomSelect(roomId);
    set({ ...FRESH, selectedRoom: roomId, page: "room", snapshot: await api.roomState() });
  },

  leaveRoom: async () => {
    const { snapshot, notify } = get();
    // First: the page of a free room would take it again.
    set({ selectedRoom: null, leftRoom: true, page: "room", ...FRESH });
    if (snapshot?.lesson?.mine) {
      const silent = await api.lessonEnd();
      const name = (pk: string) => snapshot.pcs.find((pc) => pc.agent_pk === pk)?.pc_name ?? pk;
      if (silent.length > 0) notify(t("lesson.not_confirmed", { list: silent.map(name).join(", ") }), "error");
    }
    await api.roomSelect(null);
    set({ snapshot: null });
  },

  dropLesson: async () => {
    await get().leaveRoom();
    set({ leftRoom: false });
    await get().refresh();
  },

  openPage: (page) => set({ page }),

  notify: (text, kind = "info", action) =>
    set((s) => {
      const old = s.notice?.kind === "error" ? s.notice : s.failure;
      const id = Math.max(s.notice?.id ?? 0, s.failure?.id ?? 0) + 1;
      return { notice: { id, text, kind, action }, failure: old?.text === text ? null : old };
    }),

  run: async (action) => {
    try {
      await action();
      return true;
    } catch (e) {
      const { code, params } = api.toAppError(e);
      if (code === "admin_locked") {
        set({ adminUnlocked: false });
        return new Promise((resolve) => {
          set({
            unlocking: {
              done: () => void get().run(action).then(resolve),
              cancelled: () => resolve(false),
            },
          });
        });
      }
      const text =
        code === "busy" && typeof params.owner_name === "string"
          ? busyText(params.owner_name, "room")
          : errorText(code, params);
      get().notify(text, "error");
      return false;
    }
  },
}));

export const hideNotice = (id: number): void =>
  useStore.setState((s) => ({
    notice: s.notice?.id === id ? null : s.notice,
    failure: s.failure?.id === id ? null : s.failure,
  }));

/** All messages of the window. */
export const useNotices = (): ToastItem[] => {
  const { notice, failure } = useStore();
  return [failure, notice].filter((item) => item !== null);
};

/** The new state of the room; tells about the hands that have just gone up (7.7.4). */
export function showRoom(snapshot: api.RoomSnapshot | null): void {
  const { snapshot: old, notify } = useStore.getState();
  useStore.setState({ snapshot });
  if (snapshot === null || old?.room_id !== snapshot.room_id) return;
  const before = new Set(old.pcs.filter((pc) => pc.hand_ms !== null).map((pc) => pc.agent_pk));
  const up = snapshot.pcs.filter((pc) => pc.hand_ms !== null && !before.has(pc.agent_pk));
  if (up.length > 0) notify(t("hand.notice", { name: up.map(personText).join(", ") }));
}

/** Locks with the text that the teacher used last. */
export function lockScreens(targets: api.Targets): Promise<api.ActionResult[]> {
  const text = useStore.getState().lockText ?? t("lock.default_text");
  useStore.setState({ lockText: text });
  return api.lockSet(targets, { on: true, text });
}

/** Begins to talk; a microphone that stops by itself is told until it is on again. */
export function talk(targets: api.Targets): Promise<void> {
  useStore.setState({ micLost: null });
  return micStart(targets, () => useStore.setState({ micLost: targets }));
}

/** Tells which computers refused an action, by the reason. */
export function reportResults(results: api.ActionResult[], name: (pk: string) => string): void {
  const failed = results.filter((r) => r.error !== null);
  if (failed.length === 0) return;
  const text = [...new Set(failed.map((r) => r.error ?? ""))].map((code) => {
    const names = failed.filter((r) => r.error === code).map((r) => name(r.agent_pk));
    return `${t("action.failed", { count: names.length, list: names.join(", ") })}. ${errorText(code)}`;
  });
  useStore.getState().notify(text.join(" "), "error");
}
