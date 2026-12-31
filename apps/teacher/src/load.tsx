import { Button, errorText, Note, t } from "@linor/ui-kit";
import { useCallback, useState } from "react";
import * as api from "./api";

/** For data that a page asks for again and again: the last failure stands on the page. */
export function useLoad(ask: () => Promise<void>) {
  const [failed, setFailed] = useState<string>();
  const load = useCallback(async () => {
    try {
      await ask();
      setFailed(undefined);
    } catch (e) {
      const { code, params } = api.toAppError(e);
      // The section closed itself; its event opens another page.
      if (code !== "admin_locked") setFailed(errorText(code, params));
    }
  }, [ask]);
  return { load, failed };
}

/** What the page shows is old or missing. */
export function LoadError({ text, onRetry }: { text?: string; onRetry: () => void }) {
  if (text === undefined) return null;
  return (
    <Note
      role="alert"
      className="mb-4"
      action={
        <Button small kind="secondary" onClick={onRetry}>
          {t("common.retry")}
        </Button>
      }
    >
      <strong className="font-extrabold">{t("common.load_failed")}</strong>{" "}
      <span className="font-normal">{`${t("common.load_old")} ${text}`}</span>
    </Note>
  );
}
