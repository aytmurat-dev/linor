import { Button, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import type { ShownPoll } from "../api";

export function PollView({ poll, onAnswer }: {
  poll: ShownPoll;
  /** `null`: the time is over. */
  onAnswer: (pollId: string, option: number | null) => void;
}) {
  const { poll_id } = poll;
  const [chosen, setChosen] = useState<number | null>(null);
  const [end] = useState(() => Date.now() + poll.left_ms);
  const [left, setLeft] = useState(poll.left_ms);

  useEffect(() => {
    const timer = setInterval(() => {
      const next = end - Date.now();
      setLeft(Math.max(0, next));
      if (next <= 0) onAnswer(poll_id, null);
    }, 500);
    return () => clearInterval(timer);
  }, [end, poll_id, onAnswer]);

  return (
    <main className="flex h-full flex-col gap-3 bg-white p-5">
      <fieldset className="min-h-0 flex-1 overflow-y-auto">
        <legend className="mb-3 text-lg font-semibold break-words whitespace-pre-wrap">
          {poll.question}
        </legend>
        {poll.options.map((option, i) => (
          <label
            key={i}
            className="mb-1.5 flex cursor-pointer items-start gap-2.5 rounded-md border border-line px-3 py-2 break-words has-checked:border-accent has-checked:bg-ground"
          >
            <input
              type="radio"
              name="option"
              className="mt-1 accent-accent"
              checked={chosen === i}
              onChange={() => setChosen(i)}
            />
            <span className="min-w-0">{option}</span>
          </label>
        ))}
      </fieldset>
      <div className="flex items-center justify-between">
        <span className="text-muted">
          {t("poll.left", { seconds: Math.ceil(left / 1000) })}
        </span>
        <Button disabled={chosen === null} onClick={() => onAnswer(poll_id, chosen)}>
          {t("poll.send")}
        </Button>
      </div>
    </main>
  );
}
