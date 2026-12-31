import type { ReactNode } from "react";

/** What is going on with all the computers, before their tiles. */
export function Banner({ tone, title, text, children }: { tone: string; title: string; text: string; children?: ReactNode }) {
  return (
    <section className={`mb-6 flex flex-wrap items-center gap-x-8 gap-y-4 rounded-lg px-7 py-6.5 ${tone}`}>
      <div className="min-w-0 flex-1 basis-95">
        <h2 className="font-tall text-5xl leading-[0.95] font-extrabold">{title}</h2>
        <p className="mt-2.5 text-[1.0625rem] font-semibold">{text}</p>
      </div>
      {children}
    </section>
  );
}
