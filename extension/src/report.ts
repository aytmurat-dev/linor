import type { Native } from "./native";
import { parseTarget } from "./rules";

const MAX_TITLE = 120;

/** A page that changes without loading (YouTube) gets its new title a moment later. */
const TITLE_MS = 1000;
const TABS_MS = 300;
const timers = new Map<number, ReturnType<typeof setTimeout>>();

export function reportSoon(native: Pick<Native, "post">, tabId: number): void {
  clearTimeout(timers.get(tabId));
  const report = () => {
    timers.delete(tabId);
    void reportPage(native, tabId);
  };
  timers.set(tabId, setTimeout(report, TITLE_MS));
}

const MAX_HOSTS = 20;
let tabsTimer: ReturnType<typeof setTimeout> | undefined;

/** Tells the agent the sites of all tabs, once after several changes. */
export function reportTabs(native: Pick<Native, "post">): void {
  clearTimeout(tabsTimer);
  tabsTimer = setTimeout(async () => {
    const tabs = await chrome.tabs.query({}).catch(() => []);
    const [front] = await chrome.tabs.query({ active: true, lastFocusedWindow: true }).catch(() => []);
    const host = (tab?: chrome.tabs.Tab) => parseTarget(tab?.url)?.host ?? "";
    const hosts = [...new Set(tabs.map(host).filter(Boolean))].slice(0, MAX_HOSTS);
    native.post({ t: "tabs", front: host(front), hosts });
  }, TABS_MS);
}

/** Tells the agent which page the tab shows; the query of the address stays here. */
export async function reportPage(native: Pick<Native, "post">, tabId: number): Promise<void> {
  const tab = await chrome.tabs.get(tabId).catch(() => null);
  const target = parseTarget(tab?.url);
  if (!tab || !target) return;
  native.post({
    t: "page",
    ...target,
    title: [...(tab.title ?? "")].slice(0, MAX_TITLE).join(""),
    tab_id: tabId,
    ts_ms: Date.now(),
    active: tab.active,
  });
}
