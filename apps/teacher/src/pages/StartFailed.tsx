import { Broken, Button, t } from "@linor/ui-kit";
import * as api from "../api";

/** The data could not be opened: there is no page to go to. */
export function StartFailed({ failure }: { failure: api.StartFailure }) {
  return (
    <Broken
      title={t("start.failed")}
      actions={
        <>
          <Button kind="secondary" icon="folder" onClick={() => void api.startFolder()}>
            {t("start.folder")}
          </Button>
          <Button kind="bare" onClick={() => void api.startQuit()}>
            {t("common.close")}
          </Button>
        </>
      }
    >
      {failure.code === "db_newer" ? (
        <p>{t("error.db_newer")}</p>
      ) : (
        <>
          <p>{t("start.again")}</p>
          <p className="text-base break-words text-muted select-text">{failure.error}</p>
        </>
      )}
      <div className="w-fit rounded-md bg-ground px-4 py-3 text-[0.9375rem] leading-relaxed">
        <p>{t("start.manual")}</p>
        <p>
          {t("start.dir")} <strong className="break-all select-text">{failure.dir}</strong>
        </p>
      </div>
    </Broken>
  );
}
