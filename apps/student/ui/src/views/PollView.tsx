import { Button, Icon, t, type IconName, type TextKey } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import { pollAnswer, pollClose, type Poll } from "../api";

const BARS = 30;
/** What became of the question stays on the screen so long. */
const AFTER_MS = 4_000;

const ENDS: Record<"over" | "lost", [IconName, TextKey, TextKey]> = {
  over: ["clock", "poll.over", "poll.over_text"],
  lost: ["wifi", "poll.lost", "poll.lost_text"],
};

/** What became of the question. */
function End({ poll }: { poll: Poll }) {
  const { poll_id, ends_ms, state, answer } = poll;
  useEffect(() => {
    // The connection may come back until the end of the question.
    const wait = state === "lost" ? Math.max(0, ends_ms - Date.now()) : 0;
    const timer = setTimeout(() => pollClose(poll_id), wait + AFTER_MS);
    return () => clearTimeout(timer);
  }, [poll_id, ends_ms, state]);
  const [icon, head, text] = state === "over" || state === "lost" ? ENDS[state] : ([undefined, "poll.sent", undefined] as const);
  return (
    <div role="status" className="flex flex-1 animate-pop flex-col items-center justify-center gap-3 px-6 pb-4 text-center">
      {icon ? (
        <Icon name={icon} className="size-13" />
      ) : (
        <span aria-hidden className="font-tall text-8xl leading-[0.85] font-black text-pink">
          {String.fromCharCode(65 + (answer ?? 0))}
        </span>
      )}
      <strong className="mt-2 text-xl">{t(head)}</strong>
      {text && <p>{t(text)}</p>}
    </div>
  );
}

/** A question of the teacher (7.6.1). */
export function PollView({ poll }: { poll: Poll }) {
  const [chosen, setChosen] = useState<number>();
  const [now, setNow] = useState(() => Date.now());
  const [opened] = useState(now);
  useEffect(() => {
    // It stands still when the question is not open any more.
    if (poll.state !== "open") return;
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [poll.state]);
  const rest = poll.state === "over" ? 0 : Math.max(0, poll.ends_ms - now);
  const left = Math.ceil(rest / 1000);
  const part = rest / Math.max(1, poll.ends_ms - opened);

  return (
    <main className="flex h-full flex-col bg-white">
      <header className="dark shrink-0 bg-pink px-6 pt-5 pb-4 text-white">
        <h1 className="max-h-24 overflow-y-auto text-2xl leading-tight font-extrabold break-words">{poll.question}</h1>
        <div className="mt-3.5 flex items-end gap-3.5">
          <div aria-hidden className="flex h-5.5 flex-1 items-end gap-0.75">
            {Array.from({ length: BARS }, (_, i) => (
              <span
                key={i}
                className="h-full flex-1 origin-bottom bg-white transition-transform duration-400"
                style={{ transform: i < part * BARS ? undefined : "scaleY(.15)" }}
              />
            ))}
          </div>
          <strong role="timer" className="leading-none tabular-nums">
            {t("poll.left", { seconds: left })}
          </strong>
        </div>
      </header>
      {poll.state !== "open" ? (
        <End poll={poll} />
      ) : (
        <>
          <div role="radiogroup" aria-label={poll.question} className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto px-6 pt-4 pb-1">
            {poll.options.map((text, i) => (
              <label
                // Two options may have the same text.
                key={i}
                className="relative flex min-h-13 shrink-0 items-center gap-4 rounded-md border-2 border-field px-4 py-1 text-xl leading-tight font-bold transition-colors hover:bg-ground has-checked:border-pink has-checked:bg-pink has-checked:text-white has-focus-visible:outline-3 has-focus-visible:outline-offset-2 has-focus-visible:outline-link"
              >
                <input
                  type="radio"
                  name="option"
                  aria-label={text}
                  className="absolute opacity-0"
                  checked={chosen === i}
                  onChange={() => setChosen(i)}
                />
                <span aria-hidden className="w-5 shrink-0 font-tall text-3xl leading-none font-extrabold">
                  {String.fromCharCode(65 + i)}
                </span>
                <span className="min-w-0 break-words">{text}</span>
              </label>
            ))}
          </div>
          <div className="px-6 pt-3 pb-5">
            <Button
              className="min-h-13 w-full text-lg"
              disabled={chosen === undefined}
              onClick={() => chosen !== undefined && pollAnswer(poll.poll_id, chosen)}
            >
              {t("poll.answer")}
            </Button>
          </div>
        </>
      )}
    </main>
  );
}
