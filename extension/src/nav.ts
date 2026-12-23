import type { Native } from "./native";
import { blockedPage, matchesRule, parseTarget } from "./rules";

const ALLOW_MS = 30_000;

/** Asks the agent about every page that a tab opens. */
export class Navigation {
  private block: string[] = [];
  private readonly allowed = new Map<string, number>();
  /** The last address of each tab: a late answer must not touch the next page. */
  private readonly current = new Map<number, string>();

  constructor(private readonly native: Pick<Native, "ask">) {}

  setRules(block: string[]): void {
    this.block = block;
    this.allowed.clear();
  }

  forget(tabId: number): void {
    this.current.delete(tabId);
  }

  async check(tabId: number, address: string): Promise<void> {
    this.current.set(tabId, address);
    const target = parseTarget(address);
    if (!target) return;
    const reason = await this.reason(target.host, target.path);
    if (reason === null || this.current.get(tabId) !== address) return;
    const url = chrome.runtime.getURL(blockedPage(target.host, reason));
    // The tab may be closed already.
    await chrome.tabs.update(tabId, { url }).catch(() => undefined);
  }

  /** Why the page is blocked; `null`: it stays open. */
  private async reason(host: string, path: string): Promise<string | null> {
    if (this.block.some((rule) => matchesRule(rule, { host, path }))) return "path";
    if ((this.allowed.get(host) ?? 0) > Date.now()) return null;
    const rules = this.block;
    const answer = await this.native.ask({ t: "check", host, path });
    if (!answer?.ok) return null;
    if (answer.action === "block") return String(answer.reason ?? "");
    // An answer to the rules before the last change must not stay.
    if (rules === this.block) {
      if (this.allowed.size >= 1000) this.allowed.clear();
      this.allowed.set(host, Date.now() + ALLOW_MS);
    }
    return null;
  }
}
