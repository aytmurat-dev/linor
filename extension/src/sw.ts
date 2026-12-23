import { Native, type Message } from "./native";
import { Navigation } from "./nav";
import { reportPage } from "./report";
import { installRules, type RulesMessage } from "./rules";

const ALARM = "connection";

let installing: Promise<void> = Promise.resolve();

function onRules(message: RulesMessage): void {
  const { version, lang, block } = message;
  navigation.setRules(block);
  void chrome.storage.session.set({ version, lang });
  // Two changes at once would mix the numbers of the rules.
  installing = installing.then(() => installRules(block)).catch((e) => console.error("rules", e));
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
  if (frameId === 0) void navigation.check(tabId, url);
});
chrome.tabs.onUpdated.addListener((tabId, { url }) => {
  if (url) void navigation.check(tabId, url);
});
chrome.tabs.onRemoved.addListener((tabId) => navigation.forget(tabId));
chrome.webNavigation.onCompleted.addListener(({ frameId, tabId }) => {
  if (frameId === 0) void reportPage(native, tabId);
});
chrome.tabs.onActivated.addListener(({ tabId }) => void reportPage(native, tabId));

chrome.runtime.onMessage.addListener((message: Message, _sender, reply) => {
  if (message.t !== "request_access") return;
  reply(native.post({ t: "request_access", host: String(message.host) }));
});

chrome.alarms.onAlarm.addListener(({ name }) => {
  if (name === ALARM) native.connect();
});
void chrome.alarms.create(ALARM, { periodInMinutes: 1 });
native.connect();
