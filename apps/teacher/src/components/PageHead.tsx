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
