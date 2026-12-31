import { Icon, t, TileCanvas } from "@linor/ui-kit";
import { demoSource, refreshDemo, type UiInfo } from "../api";

/** The teacher's screen. */
export function DemoView({ info }: { info: UiInfo | null }) {
  const name = info?.teacher ?? "";
  return (
    <main className="flex h-full flex-col bg-ink">
      <header className="dark flex min-h-11.5 shrink-0 items-center gap-3 bg-link px-5 text-[1.0625rem] font-bold text-white">
        <Icon name="show" />
        <span className="min-w-0 truncate">{name === "" ? t("demo.shows_teacher") : t("demo.shows", { name })}</span>
        <span className="ml-auto flex shrink-0 items-center gap-2 text-base font-semibold">
          {info?.voice ? (
            <>
              <Icon name="mic" />
              {t("demo.speaks")}
            </>
          ) : (
            info?.demo === "window" && t("demo.movable")
          )}
        </span>
      </header>
      <div className="min-h-0 flex-1">
        <TileCanvas source={demoSource} onNeedRefresh={refreshDemo} />
      </div>
    </main>
  );
}
