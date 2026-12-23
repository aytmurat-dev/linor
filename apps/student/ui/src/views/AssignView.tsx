import { Button, t } from "@linor/ui-kit";
import { useEffect } from "react";
import { loginConfirm } from "../api";

const SILENCE_MS = 30_000;

/** Is it you? Silence means yes (7.3.4). */
export function AssignView({ name }: { name: string }) {
  useEffect(() => {
    const timer = setTimeout(() => loginConfirm(true), SILENCE_MS);
    return () => clearTimeout(timer);
  }, []);
  return (
    <main className="flex h-full flex-col justify-between gap-3 border-2 border-accent bg-white p-4">
      <p role="alert" className="min-h-0 overflow-y-auto text-lg break-words">
        {t("login.is_it_you", { name })}
      </p>
      <div className="flex justify-end gap-2">
        <Button kind="secondary" onClick={() => loginConfirm(false)}>
          {t("login.no")}
        </Button>
        <Button onClick={() => loginConfirm(true)}>{t("login.yes")}</Button>
      </div>
    </main>
  );
}
