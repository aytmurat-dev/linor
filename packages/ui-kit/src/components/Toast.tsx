import { useEffect } from "react";

const SHOW_MS = 5_000;

/** Short notice at the bottom. Give it a new `key` for every new text. */
export function Toast({ text, kind = "info", onDone }: {
  text: string;
  kind?: "info" | "error";
  onDone: () => void;
}) {
  useEffect(() => {
    const timer = setTimeout(onDone, SHOW_MS);
    return () => clearTimeout(timer);
  }, [onDone]);

  return (
    <div
      role={kind === "error" ? "alert" : "status"}
      className={`fixed bottom-5 left-1/2 z-50 max-w-xl -translate-x-1/2 rounded-md px-4 py-2.5 text-white shadow-lg ${kind === "error" ? "bg-danger" : "bg-ink"}`}
    >
      {text}
    </div>
  );
}
