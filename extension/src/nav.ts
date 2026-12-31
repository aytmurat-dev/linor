import type { Native } from "./native";
import { blockedPage, matchesRule, parseTarget, pathReason } from "./rules";

const ALLOW_MS = 30_000;

/** Asks the agent about every page that a tab opens. */
export class Navigation {
  private block: string[] = [];
  private readonly allowed = new Map<string, number>();
  /** The last address of each tab: a late answer must not touch the next page. */
  private readonly current = new Map<number, string>();
  /** What the tab showed before the page of the block, and what it wanted. */
  private readonly blocked = new Map<number, { address: string; before: string | undefined }>();
  private readonly opened = new Map<number, string>();

  constructor(private readonly native: Pick<Native, "ask">) {}

  setRules(block: string[]): void {
    this.block = block;
    this.allowed.clear();
  }

  forget(tabId: number): void {
    this.current.delete(tabId);
    this.blocked.delete(tabId);
    this.opened.delete(tabId);
  }

  /** Where the tab was before the block; `undefined`: nowhere. */
  before(tabId: number): string | undefined {
    return this.blocked.get(tabId)?.before;
  }

  /** Opens the page that was blocked when the rules allow it now. */
  async retry(tabId: number): Promise<boolean> {
    const address = this.blocked.get(tabId)?.address;
    const target = parseTarget(address);
    if (!address || !target) return false;
    if ((await this.reason(target.host, target.path)) !== null) return false;
    await chrome.tabs.update(tabId, { url: address }).catch(() => undefined);
    return true;
  }

  async check(tabId: number, address: string): Promise<void> {
    this.current.set(tabId, address);
    const target = parseTarget(address);
    if (!target) return;
    const reason = await this.reason(target.host, target.path);
    if (this.current.get(tabId) !== address) return;
    if (reason === null) {
      this.opened.set(tabId, address);
      return;
    }
    this.blocked.set(tabId, { address, before: this.opened.get(tabId) });
    const url = chrome.runtime.getURL(blockedPage(target.host, reason));
    // The tab may be closed already.
    await chrome.tabs.update(tabId, { url }).catch(() => undefined);
  }

  /** Why the page is blocked; `null`: it stays open. */
  private async reason(host: string, path: string): Promise<string | null> {
    const closed = this.block.find((rule) => matchesRule(rule, { host, path }));
    if (closed !== undefined) return pathReason(closed);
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
