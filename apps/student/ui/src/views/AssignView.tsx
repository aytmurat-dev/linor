import { Button, t } from "@linor/ui-kit";
import { useEffect } from "react";

/** Silence means yes after this time. */
const WAIT_MS = 30_000;

export function AssignView({ name, onAnswer }: { name: string; onAnswer: (ok: boolean) => void }) {
  useEffect(() => {
    const timer = setTimeout(() => onAnswer(true), WAIT_MS);
    return () => clearTimeout(timer);
  }, [name, onAnswer]);

  return (
    <main className="flex h-full flex-col justify-center gap-4 border-2 border-accent bg-white p-5 text-center">
      <p role="alert" className="text-lg break-words">
        {t("login.are_you", { name })}
      </p>
      <div className="flex justify-center gap-2">
        <Button autoFocus onClick={() => onAnswer(true)}>
          {t("login.yes")}
        </Button>
        <Button kind="secondary" onClick={() => onAnswer(false)}>
          {t("login.no")}
        </Button>
      </div>
    </main>
  );
}
