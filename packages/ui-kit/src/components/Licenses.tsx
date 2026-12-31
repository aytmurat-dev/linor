import { useState } from "react";
import { Icon } from "./Icon";

export interface LicensePart {
  /** With the version. */
  name: string;
  license: string;
  text: string;
}

/** Reads what `cargo xtask licenses` has written: tables of the parts, then the texts of the licenses. */
export function parseLicenses(file: string): LicensePart[] {
  const licenses = new Map<string, string>();
  const [tables = "", ...sections] = file.replaceAll("\r", "").split(/^### /m);
  for (const line of tables.split("\n")) {
    const [, name, version, license, url] = line.split("|").map((cell) => cell.trim());
    if (url?.startsWith("http")) licenses.set(`${name} ${version}`, license ?? "");
  }
  const texts = new Map<string, string>();
  // The texts stand between two of these.
  const fence = /^~~~~(text)?\n?/gm;
  let owners: string[] = [];
  for (const section of sections) {
    const end = section.indexOf("\n");
    const names = section.slice(0, end).split(", ");
    // A text has headings of its own.
    const inside = !names.every((name) => licenses.has(name));
    if (!inside) owners = names;
    const text = inside ? `### ${section}` : section.slice(end + 1);
    for (const name of owners) texts.set(name, (texts.get(name) ?? "") + text);
  }
  return [...licenses].map(([name, license]) => ({ name, license, text: (texts.get(name) ?? "").replace(fence, "").trim() }));
}

function Item({ part }: { part: LicensePart }) {
  // The texts are long, and there are hundreds of them.
  const [open, setOpen] = useState(false);
  return (
    <details className="group border-b border-line" onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary className="flex min-h-13 cursor-pointer list-none items-center gap-4 py-2 text-[1.0625rem] font-bold">
        <span className="min-w-0 flex-1 wrap-anywhere">{part.name}</span>
        <span className="font-normal text-muted">{part.license}</span>
        <Icon name="down" className="size-4.5 transition-transform group-open:rotate-180" />
      </summary>
      {open && (
        <pre className="mb-4.5 rounded-sm bg-ground px-4.5 py-4 font-mono text-sm whitespace-pre-wrap select-text wrap-anywhere">
          {part.text || part.license}
        </pre>
      )}
    </details>
  );
}

export function LicenseList({ parts }: { parts: LicensePart[] }) {
  return (
    <div className="border-t border-line">
      {parts.map((part) => (
        <Item key={part.name} part={part} />
      ))}
    </div>
  );
}
