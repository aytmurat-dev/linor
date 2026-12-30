import { Native, type Message } from "./native";
import { Navigation } from "./nav";
import { reportPage, reportSoon, reportTabs } from "./report";
import { installRules, type RulesMessage } from "./rules";

const ALARM = "connection";
const BLOCKED = chrome.runtime.getURL("blocked.html");

/** An older agent does not know the message about the tabs. */
let tabsWanted = false;
const tellTabs = () => {
  if (tabsWanted) reportTabs(native);
};

let installing: Promise<void> = Promise.resolve();

function onRules(message: RulesMessage): void {
  const { version, lang, block } = message;
  navigation.setRules(block);
  tabsWanted = message.tabs === true;
  tellTabs();
  void chrome.storage.session.set({ version, lang });
  // Two changes at once would mix the numbers of the rules.
  installing = installing
    .then(() => installRules(block))
    .catch((e) => console.error("rules", e))
    .then(checkTabs);
}

/** The rules hold for the open pages too, and a page that is allowed now comes back. */
async function checkTabs(): Promise<void> {
  for (const { id, url } of await chrome.tabs.query({})) {
    if (id === undefined || !url) continue;
    if (url.startsWith(BLOCKED)) void navigation.retry(id);
    else void navigation.check(id, url);
  }
}

const native = new Native((message: Message) => {
  if (message.t === "rules") onRules(message as unknown as RulesMessage);
});
const navigation = new Navigation(native);

// The browser wakes the worker only for listeners that exist after its first run.
chrome.webNavigation.onBeforeNavigate.addListener(({ frameId, tabId, url }) => {
  if (frameId === 0) void navigation.check(tabId, url);
});
chrome.webNavigation.onHistoryStateUpdated.addListener(({ frameId, tabId, url }) => {
  if (frameId !== 0) return;
  void navigation.check(tabId, url);
  reportSoon(native, tabId);
});
chrome.tabs.onUpdated.addListener((tabId, { url }) => {
  if (!url) return;
  void navigation.check(tabId, url);
  tellTabs();
});
chrome.tabs.onRemoved.addListener((tabId) => {
  navigation.forget(tabId);
  tellTabs();
});
chrome.windows.onFocusChanged.addListener(tellTabs);
chrome.webNavigation.onCompleted.addListener(({ frameId, tabId }) => {
  if (frameId === 0) void reportPage(native, tabId);
});
chrome.tabs.onActivated.addListener(({ tabId }) => {
  void reportPage(native, tabId);
  tellTabs();
});

/** The buttons of the blocked page. A site can show that page in a frame, but not use it. */
async function button(message: Message, tabId: number): Promise<boolean> {
  if (message.t === "request_access") {
    const answer = await native.ask({ t: "request_access", host: String(message.host) });
    return answer?.ok === true;
  }
  if (message.t === "retry") return navigation.retry(tabId);
  if (message.t === "back") {
    await chrome.tabs.update(tabId, { url: navigation.before(tabId) ?? "chrome://newtab/" });
    return true;
  }
  return false;
}
chrome.runtime.onMessage.addListener((message: Message, { tab, frameId, url }, reply) => {
  if (tab?.id === undefined || frameId !== 0 || !url?.startsWith(BLOCKED)) return false;
  button(message, tab.id).then(reply, () => reply(false));
  return true; // the answer comes later
});

chrome.alarms.onAlarm.addListener(({ name }) => {
  if (name === ALARM) native.connect();
});
void chrome.alarms.create(ALARM, { periodInMinutes: 1 });
native.connect();
