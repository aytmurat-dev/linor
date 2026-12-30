import type { ReactNode } from "react";

/** The name of a page, one sentence about it, and at the right what is done with all of it. */
export function PageHead({ title, help, children }: { title: string; help?: string; children?: ReactNode }) {
  return (
    <header className="mb-7 flex flex-wrap items-end gap-x-5 gap-y-3">
      <div className="min-w-0 flex-1 basis-80">
        <h1 className="text-[2rem] leading-tight font-extrabold tracking-tight">{title}</h1>
        {help !== undefined && <p className="mt-1.5 max-w-prose text-muted">{help}</p>}
      </div>
      {children}
    </header>
  );
}

/** The place of a page under the top bar. */
export const PAGE = "min-h-0 min-w-0 flex-1 overflow-y-auto bg-white px-8 pt-8 pb-10 max-lg:px-4 max-lg:pt-5";

/** A section of the room: the class at the left, what is decided about it at the right. */
export function Split({ title, choice, side, dark = false, sideLabel, children }: {
  /** Not there while the page speaks for itself. */
  title?: string;
  /** Beside the title. */
  choice?: ReactNode;
  side: ReactNode;
  dark?: boolean;
  sideLabel: string;
  children: ReactNode;
}) {
  return (
    <main className="min-h-0 flex-1 overflow-y-auto bg-white">
      <div className="flex min-h-full flex-wrap">
        <div className="min-w-0 grow-999 basis-145 px-7.5 pt-7 pb-8 max-lg:px-4 max-lg:pt-5">
          {title !== undefined && (
            <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
              <h1 className="text-[2rem] leading-tight font-extrabold tracking-tight">{title}</h1>
              <div className="ml-auto max-lg:ml-0">{choice}</div>
            </div>
          )}
          {children}
        </div>
        <aside
          aria-label={sideLabel}
          className={`flex grow basis-84 flex-col gap-7 px-7 pt-7 pb-8 max-lg:px-4 ${dark ? "dark bg-ink text-white" : "bg-ground"}`}
        >
          {side}
        </aside>
      </div>
    </main>
  );
}
