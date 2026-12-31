import type { WallpaperStyle } from "@linor/proto";
import { Button, Modal, t } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { LoadError, useLoad } from "../load";
import { useStore } from "../store";
import { whenText } from "../text";
import { toJpeg } from "../wallpaper";
import { Whom } from "./ActionModals";

const REFRESH_MS = 2_000;
const STYLES = ["fill", "fit"] as const satisfies WallpaperStyle[];

/** The picture on the desktops of the whole room (11.6). */
export function WallpaperModal({ onClose }: { onClose: () => void }) {
  const { run, notify } = useStore();
  const [info, setInfo] = useState<api.WallpaperInfo>();
  const [url, setUrl] = useState<string>();
  const [working, setWorking] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  const { load, failed } = useLoad(useCallback(async () => setInfo(await api.wallpaperInfo()), []));
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), REFRESH_MS);
    return () => clearInterval(timer);
  }, [load]);
  const now = info?.now ?? null;
  const sha256 = now?.sha256;
  const known = info !== undefined;
  useEffect(() => {
    if (sha256 === undefined) return;
    let active = true;
    let made: string | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const ask = () =>
      void api.wallpaperPicture(sha256).then(
        (bytes) => {
          if (!active) return;
          made = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
          setUrl(made);
        },
        // A picture that another teacher has set comes from a computer a little later.
        () => {
          if (active) timer = setTimeout(ask, REFRESH_MS);
        },
      );
    ask();
    return () => {
      active = false;
      clearTimeout(timer);
      setUrl(undefined);
      if (made !== undefined) URL.revokeObjectURL(made);
    };
  }, [sha256]);

  const act = async (action: () => Promise<void>) => {
    setWorking(true);
    await run(action);
    await load();
    setWorking(false);
  };
  const take = (picture: File) =>
    void act(async () => {
      let jpeg;
      try {
        jpeg = await toJpeg(picture);
      } catch {
        notify(t("error.picture_bad"), "error");
        return;
      }
      await api.wallpaperSet(jpeg, now?.style ?? "fill");
    });
  return (
    <Modal
      title={t("wallpaper.title")}
      onClose={onClose}
      footer={
        <div className="flex w-full flex-col gap-1.5">
          <Button icon="file" disabled={!known || working} onClick={() => file.current?.click()}>
            {working ? t("common.wait") : t(now === null ? "wallpaper.choose" : "wallpaper.choose_other")}
          </Button>
          {info?.previous === true && (
            <Button kind="secondary" icon="restore" disabled={working} onClick={() => void act(api.wallpaperPrevious)}>
              {t("wallpaper.previous")}
            </Button>
          )}
          {now !== null && (
            <Button kind="bare" icon="x" disabled={working} onClick={() => void act(api.wallpaperRemove)}>
              {t("wallpaper.remove")}
            </Button>
          )}
        </div>
      }
    >
      <Whom text={known ? t("wallpaper.whom", { count: info.connected }) : undefined} />
      <LoadError text={failed} onRetry={() => void load()} />
      {known && now === null && <p className="mb-4">{t("wallpaper.none")}</p>}
      {now !== null && (
        <>
          <div className="flex aspect-video items-center justify-center overflow-hidden rounded-sm bg-ink">
            {url !== undefined && (
              <img src={url} alt={t("wallpaper.title")} className={`size-full ${now.style === "fit" ? "object-contain" : "object-cover"}`} />
            )}
          </div>
          <div role="group" aria-label={t("wallpaper.style")} className="mt-2.5 flex flex-wrap gap-1.5">
            {STYLES.map((style) => (
              <Button
                key={style}
                small
                kind={now.style === style ? "primary" : "secondary"}
                aria-pressed={now.style === style}
                disabled={working}
                onClick={() => now.style !== style && void act(() => api.wallpaperRestyle(style))}
              >
                {t(`wallpaper.${style}`)}
              </Button>
            ))}
          </div>
          <p className="mt-2.5 text-sm text-muted">
            {t("wallpaper.by", { name: now.by || "–", time: whenText(now.set_ms) })}
            <span className="block">{t("wallpaper.have", { count: info?.have ?? 0, total: info?.connected ?? 0 })}</span>
          </p>
        </>
      )}
      {known && info.old > 0 && <p className="mt-2.5 text-sm font-semibold text-warn">{t("wallpaper.old", { count: info.old })}</p>}
      {known && info.admins > 0 && <p className="mt-2.5 text-sm font-semibold text-warn">{t("wallpaper.admins", { count: info.admins })}</p>}
      <input
        ref={file}
        type="file"
        hidden
        aria-label={t("wallpaper.choose")}
        accept="image/png,image/jpeg"
        onChange={(e) => {
          const [picture] = e.target.files ?? [];
          // The same file may be chosen again.
          e.target.value = "";
          if (picture) take(picture);
        }}
      />
    </Modal>
  );
}
