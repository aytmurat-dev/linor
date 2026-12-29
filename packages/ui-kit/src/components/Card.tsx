import type { ReactNode } from "react";

/** A part of a long page under a line: its name at the left, its content beside it. */
export function Card({ title, help, children, className = "" }: {
  title: ReactNode;
  help?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={`grid gap-x-8 gap-y-4 border-t border-line py-7 lg:grid-cols-[11rem_minmax(0,1fr)] ${className}`}>
      <div>
        <h2 className="text-xl leading-tight font-extrabold">{title}</h2>
        {help !== undefined && <p className="mt-1.5 max-w-prose text-sm text-muted">{help}</p>}
      </div>
      <div className="min-w-0">{children}</div>
    </section>
  );
}
