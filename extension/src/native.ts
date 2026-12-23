/** Connection to the agent of this computer through its native messaging host. */

const HOST = "uz.linor.guard";
const RETRY_S = [1, 2, 5, 10, 30];
const ANSWER_MS = 2000;

export type Message = { t: string } & Record<string, unknown>;

export class Native {
  private port: chrome.runtime.Port | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private failures = 0;
  private readonly waiting = new Map<string, (answer: Message | null) => void>();

  constructor(private readonly onMessage: (message: Message) => void) {}

  /** Connects unless a connection exists; also ends the wait for the next attempt. */
  connect(): void {
    if (this.port) return;
    clearTimeout(this.timer);
    const port = chrome.runtime.connectNative(HOST);
    this.port = port;
    port.onMessage.addListener((message: Message) => this.receive(message));
    port.onDisconnect.addListener(() => {
      void chrome.runtime.lastError; // reading it keeps the log of the browser clean
      this.lost();
    });
    this.post({ t: "hello", ext_ver: chrome.runtime.getManifest().version });
  }

  post(message: Message): boolean {
    try {
      this.port?.postMessage(message);
      return this.port !== null;
    } catch {
      return false; // the port closed and its event has not arrived yet
    }
  }

  /** The answer of the agent, or `null` when there is none in time. */
  ask(message: Message): Promise<Message | null> {
    const rid = crypto.randomUUID();
    return new Promise((resolve) => {
      const finish = (answer: Message | null) => {
        clearTimeout(timer);
        this.waiting.delete(rid);
        resolve(answer);
      };
      const timer = setTimeout(() => finish(null), ANSWER_MS);
      this.waiting.set(rid, finish);
      if (!this.post({ ...message, rid })) finish(null);
    });
  }

  private receive(message: Message): void {
    if (message.t === "error") return; // the host ends after it, so the port closes
    this.failures = 0;
    if (message.t === "re") this.waiting.get(String(message.rid))?.(message);
    else this.onMessage(message);
  }

  private lost(): void {
    this.port = null;
    for (const finish of [...this.waiting.values()]) finish(null);
    const delay = RETRY_S[Math.min(this.failures, RETRY_S.length - 1)] ?? 30;
    this.failures += 1;
    this.timer = setTimeout(() => this.connect(), delay * 1000);
  }
}
