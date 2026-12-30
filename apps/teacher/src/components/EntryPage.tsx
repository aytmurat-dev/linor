import { Button, Mark, t } from "@linor/ui-kit";
import { useLayoutEffect, type ComponentProps, type ReactNode } from "react";
import { useStore } from "../store";
import { RoomPicture } from "./RoomPicture";

export const TITLE = "text-[2.5rem] leading-[1.1] font-extrabold tracking-tight text-balance";

/** A page on the way into a room. It has its own head, so the top bar goes away meanwhile. */
export function EntryPage({ scene, about, side, children }: {
  scene: ComponentProps<typeof RoomPicture>["scene"];
  about?: ReactNode;
  /** The buttons at the right end of the head. */
  side: ReactNode;
  children: ReactNode;
}) {
  useLayoutEffect(() => {
    useStore.setState({ entering: true });
    return () => useStore.setState({ entering: false });
  }, []);
  return (
    <div className="flex min-h-0 flex-1 bg-white">
      <div aria-hidden className="w-[27%] shrink-0 overflow-hidden max-lg:w-48">
        <RoomPicture scene={scene} />
      </div>
      <main className="min-w-0 flex-1 overflow-y-auto px-14 pt-10 pb-8 max-lg:px-6">
        <div className="mb-15 flex min-h-11.5 flex-wrap items-center gap-3 max-lg:mb-8">
          <Mark className="size-7" />
          <span className="text-[1.375rem] font-extrabold">Linor</span>
          {about}
          <div className="ml-auto flex gap-2.5">{side}</div>
        </div>
        {children}
      </main>
    </div>
  );
}

export function OtherRoom({ onClick }: { onClick: () => void }) {
  return (
    <Button kind="bare" small icon="back" onClick={onClick}>
      {t("room.other")}
    </Button>
  );
}

/** The way in: as heavy as the names beside it. `label` says what the click does. */
export function Arrow({ label }: { label: string }) {
  return (
    <svg
      role="img"
      aria-label={label}
      viewBox="0 0 44 36"
      fill="none"
      stroke="currentColor"
      strokeWidth="6.5"
      className="ml-auto block h-9 w-11 shrink-0 overflow-visible transition-transform duration-200 group-hover:translate-x-1.25 motion-reduce:transition-none"
    >
      <path d="M0 18h37M22.5 3l15 15-15 15" />
    </svg>
  );
}
