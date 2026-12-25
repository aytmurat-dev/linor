import { errorText, setLang, t } from "@linor/ui-kit";
import { create } from "zustand";
import * as api from "./api";
import { busyText, personText } from "./text";

export interface Notice {
  id: number;
  text: string;
  kind: "info" | "error";
}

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
  notice: Notice | null;
  /** New PINs. They stay when the administration section locks itself: nothing else has them. */
  pins: api.PinCard[] | null;

  refresh: () => Promise<void>;
  selectRoom: (roomId: string) => Promise<void>;
  openAdmin: () => void;
  openJournal: () => void;
  openReports: () => void;
  notify: (text: string, kind?: Notice["kind"]) => void;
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
    set((s) => ({ notice: { id: (s.notice?.id ?? 0) + 1, text, kind } })),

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
