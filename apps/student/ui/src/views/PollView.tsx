import { Button, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import { pollAnswer, type Poll } from "../api";

/** A question of the teacher (7.6.1). The agent closes the window when the time is over. */
export function PollView({ poll }: { poll: Poll }) {
  const [chosen, setChosen] = useState<number>();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  const left = Math.max(0, Math.ceil((poll.ends_ms - now) / 1000));

  return (
    <main className="flex h-full flex-col gap-3 bg-white p-4">
      <h1 className="max-h-28 shrink-0 overflow-y-auto text-lg font-semibold break-words">{poll.question}</h1>
      <div role="radiogroup" aria-label={poll.question} className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto">
        {poll.options.map((text, i) => (
          <label
            // Two options may have the same text.
            key={i}
            className="flex items-start gap-2 rounded-md border border-line px-3 py-2 has-checked:border-accent has-checked:bg-accent/10"
          >
            <input
              type="radio"
              name="option"
              className="mt-1 shrink-0"
              checked={chosen === i}
              onChange={() => setChosen(i)}
            />
            <span className="min-w-0 break-words">{text}</span>
          </label>
        ))}
      </div>
      <div className="flex items-center justify-between">
        <span role="timer" className="text-muted tabular-nums">
          {t("poll.left", { seconds: left })}
        </span>
        <Button disabled={chosen === undefined} onClick={() => chosen !== undefined && pollAnswer(poll.poll_id, chosen)}>
          {t("poll.answer")}
        </Button>
      </div>
    </main>
  );
}
