// Saves the draft of the internet rules a second after the last change (2.7.5).
import * as api from "./api";
import { useStore } from "./store";

const DELAY_MS = 1_000;

let pending: {
  roomId: string;
  draft: api.PolicyDraft;
  onSaved: () => void;
  timer: ReturnType<typeof setTimeout>;
} | null = null;

/**
 * Sends the waiting change now. After a failure it stays waiting, so the publication cannot
 * miss it; only the change of a deleted room is dropped.
 */
export async function flushDraft(): Promise<void> {
  const saving = pending;
  if (saving === null) return;
  clearTimeout(saving.timer);
  try {
    await api.policyDraftSet(saving.roomId, saving.draft);
  } catch (e) {
    if (api.toAppError(e).code === "not_found" && pending === saving) pending = null;
    throw e;
  }
  if (pending === saving) pending = null;
  saving.onSaved();
}

export function saveSoon(roomId: string, draft: api.PolicyDraft, onSaved: () => void): void {
  if (pending !== null) clearTimeout(pending.timer);
  const timer = setTimeout(() => void useStore.getState().run(flushDraft), DELAY_MS);
  pending = { roomId, draft, onSaved, timer };
}
