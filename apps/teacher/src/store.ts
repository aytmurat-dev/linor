import { errorText, setLang, t, type ToastItem } from "@linor/ui-kit";
import { create } from "zustand";
import * as api from "./api";
import { busyText, personText } from "./text";

interface Store {
  status: api.Status | null;
  settings: api.Settings;
  rooms: api.Room[];
  adminUnlocked: boolean;
  snapshot: api.RoomSnapshot | null;
  selectedRoom: string | null;
  page: "room" | "admin" | "journal" | "reports";
  /** Set while the password is asked. */
  unlocking: { done: () => void; cancelled: () => void } | null;
  closeAsked: boolean;
  notice: ToastItem | null;
  /** An error that `notice` has replaced; it stays until somebody closes it. */
  failure: ToastItem | null;
  /** New PINs. They stay when the administration section locks itself: nothing else has them. */
  pins: api.PinCard[] | null;

  refresh: () => Promise<void>;
  selectRoom: (roomId: string) => Promise<void>;
  openAdmin: () => void;
  openJournal: () => void;
  openReports: () => void;
  notify: (text: string, kind?: ToastItem["kind"]) => void;
  /**
   * Runs a command and shows its error. When the administration section is closed, asks for
   * the password and tries once more. Returns true on success.
   */
  run: (action: () => Promise<void>) => Promise<boolean>;
}

export const useStore = create<Store>()((set, get) => ({
  status: null,
  settings: { lang: "uz-Latn", my_name: "", demo_mbps: null, net_mbps: null },
  rooms: [],
  adminUnlocked: false,
  snapshot: null,
  selectedRoom: null,
  page: "room",
  unlocking: null,
  closeAsked: false,
  notice: null,
  failure: null,
  pins: null,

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
      // An interrupted lesson has chosen its room already.
      const chosen = await api.roomState();
      const first = rooms.find((r) => r.room_id === chosen?.room_id) ?? rooms[0];
      if (first) await selectRoom(first.room_id);
      else set({ selectedRoom: null, snapshot: null });
    }
  },

  selectRoom: async (roomId) => {
    await api.roomSelect(roomId);
    set({ selectedRoom: roomId, page: "room", snapshot: await api.roomState() });
  },

  openAdmin: () => {
    const show = () => set({ page: "admin" });
    if (get().adminUnlocked) show();
    else set({ unlocking: { done: show, cancelled: () => undefined } });
  },

  openJournal: () => set({ page: "journal" }),
  openReports: () => set({ page: "reports" }),

  notify: (text, kind = "info") =>
    set((s) => {
      const old = s.notice?.kind === "error" ? s.notice : s.failure;
      const id = Math.max(s.notice?.id ?? 0, s.failure?.id ?? 0) + 1;
      return { notice: { id, text, kind }, failure: old?.text === text ? null : old };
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

/** Tells which computers refused an action. */
export function reportResults(results: api.ActionResult[], name: (pk: string) => string): void {
  const failed = results.filter((r) => r.error !== null);
  if (failed.length === 0) return;
  const list = failed.map((r) => `${name(r.agent_pk)} (${errorText(r.error ?? "")})`).join(", ");
  useStore.getState().notify(t("action.failed", { count: failed.length, list }), "error");
}
