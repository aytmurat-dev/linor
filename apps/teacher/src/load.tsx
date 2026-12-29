import { Button, errorText, t } from "@linor/ui-kit";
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
    <div role="alert" className="mb-4 flex items-center gap-4 rounded-md bg-danger-soft p-3 text-danger">
      <p className="flex-1">{`${t("common.load_failed")} ${text}`}</p>
      <Button kind="secondary" onClick={onRetry}>
        {t("common.retry")}
      </Button>
    </div>
  );
}
