import { Button, t } from "@linor/ui-kit";
import { useEffect } from "react";
import { loginConfirm } from "../api";

const SILENCE_MS = 30_000;

/** After "no". */
export function ToldView({ name }: { name: string }) {
  return (
    <main role="status" className="h-full overflow-y-auto bg-white px-6 py-5">
      <h1 className="text-2xl leading-tight font-extrabold">{t("login.told")}</h1>
      <p className="mt-2 text-[1.0625rem] break-words">{t("login.told_text", { name })}</p>
    </main>
  );
}

/** Is it you? Silence means yes (7.3.4). */
export function AssignView({ name }: { name: string }) {
  useEffect(() => {
    const timer = setTimeout(() => loginConfirm(true), SILENCE_MS);
    return () => clearTimeout(timer);
  }, []);
  return (
    <main className="flex h-full flex-col justify-between gap-2 bg-white px-6 py-4.5">
      <p role="alert" className="min-h-0 overflow-y-auto pb-1 text-[1.625rem] leading-[1.1] font-extrabold break-words">
        {t("login.is_it_you", { name })}
      </p>
      <p className="shrink-0 text-sm text-muted">{t("login.silence")}</p>
      <div className="flex shrink-0 gap-2">
        <Button className="min-h-13 flex-1 text-xl" onClick={() => loginConfirm(true)}>
          {t("login.yes")}
        </Button>
        <Button kind="secondary" className="min-h-13 flex-1 text-xl" onClick={() => loginConfirm(false)}>
          {t("login.no")}
        </Button>
      </div>
    </main>
  );
}
