/** Rules of the agent: a rule is `<domain>/<path>` in its canonical form (F.3 of the plan). */

export interface RulesMessage {
  version: number;
  mode: string;
  block: string[];
  allow: string[];
  lang: string;
  /** The agent wants to know the open tabs. */
  tabs?: boolean;
}

export interface Target {
  host: string;
  path: string;
}

/** The host and the path of a web page; `null` for every other address. */
export function parseTarget(address: string | undefined): Target | null {
  if (!address || !/^https?:/i.test(address)) return null;
  try {
    const url = new URL(address);
    return { host: url.hostname.replace(/\.$/, ""), path: url.pathname };
  } catch {
    return null;
  }
}

/** Many servers open `//games` as `/games`, so the slashes count once. */
function plainPath(path: string): string {
  let text = path;
  try {
    text = decodeURIComponent(path);
  } catch {
    // Not UTF-8: it stays as it is.
  }
  return text.toLowerCase().replace(/\/+/g, "/");
}

export function matchesRule(rule: string, { host, path }: Target): boolean {
  const slash = rule.indexOf("/");
  const domain = rule.slice(0, slash);
  if (slash < 0 || (host !== domain && !host.endsWith(`.${domain}`))) return false;
  const prefix = plainPath(rule.slice(slash));
  const page = plainPath(path);
  return page === prefix || page.startsWith(`${prefix}/`);
}

/** Pattern of the browser for one rule; it may contain only ASCII characters. */
export function ruleRegex(rule: string): string {
  const slash = rule.indexOf("/");
  const escape = (text: string) => text.replace(/[\\^$.*+?()[\]{}|/-]/g, "\\$&");
  const domain = escape(rule.slice(0, slash));
  const parts = plainPath(rule.slice(slash + 1)).split("/");
  const path = parts.map((part) => escape(encodeURI(part))).join("/+");
  return `^https?://([a-z0-9-]+\\.)*${domain}\\.?(:[0-9]+)?/+${path}(/|\\?|#|$)`;
}

/** The same without the port and double slashes, for a pattern that the browser refuses. */
export function ruleFilter(rule: string): string {
  const slash = rule.indexOf("/");
  // `*` and `|` mean something here, and a filter cannot escape them.
  const path = encodeURI(plainPath(rule.slice(slash))).replace(/[*|]/g, "^");
  return `||${rule.slice(0, slash)}${path}^`;
}

/** The reason of a rule with a path, for example `path:shorts`. */
export const pathReason = (rule: string): string => `path:${rule.slice(rule.indexOf("/") + 1)}`;

export function blockedPage(host: string, reason: string): string {
  return `/blocked.html?${new URLSearchParams({ h: host, r: reason })}`;
}

/** Replaces every dynamic rule of the browser. */
export async function installRules(block: string[]): Promise<void> {
  const api = chrome.declarativeNetRequest;
  const wanted = block.filter((rule) => rule.includes("/"));
  // The browser refuses long patterns and more than so many of them; one refused pattern would
  // cancel the whole change. A plain filter has neither limit.
  const usable = await Promise.all(
    wanted
      .slice(0, api.MAX_NUMBER_OF_REGEX_RULES)
      .map((rule) => api.isRegexSupported({ regex: ruleRegex(rule), isCaseSensitive: false })),
  );
  const addRules = wanted.map((rule, i): chrome.declarativeNetRequest.Rule => ({
      id: i + 1,
      action: {
        type: "redirect",
        redirect: { extensionPath: blockedPage(rule.slice(0, rule.indexOf("/")), pathReason(rule)) },
      },
      condition: {
        ...(usable[i]?.isSupported
          ? { regexFilter: ruleRegex(rule) }
          : { urlFilter: ruleFilter(rule) }),
        isUrlFilterCaseSensitive: false,
        resourceTypes: ["main_frame", "sub_frame"],
      },
    }));
  const old = await api.getDynamicRules();
  await api.updateDynamicRules({ removeRuleIds: old.map((rule) => rule.id), addRules });
}
