import { Button, IconButton, t } from "@linor/ui-kit";
import { useEffect, useId, useState, type SyntheticEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";

/** Addresses of a room that broadcast does not reach (1.9.17). */
export function ScanRanges({ roomId }: { roomId: string }) {
  const { run, notify } = useStore();
  const id = useId();
  const [ranges, setRanges] = useState<string[]>([]);
  const [text, setText] = useState("");
  const [working, setWorking] = useState(false);

  useEffect(() => {
    void run(async () => setRanges(await api.scanRangesGet(roomId)));
  }, [roomId, run]);

  const save = async (next: string[]) => {
    await api.scanRangesSet(roomId, next);
    setRanges(next);
  };
  const scan = async (e: SyntheticEvent) => {
    e.preventDefault();
    setWorking(true);
    await run(async () => {
      const more = text.split(/[\s,;]+/).filter((s) => s !== "" && !ranges.includes(s));
      if (more.length > 0) await save([...ranges, ...more]);
      setText("");
      await api.scanNow(roomId);
      notify(t("pcs.scan_done"));
    });
    setWorking(false);
  };
  return (
    <section>
      <h2 className="text-lg font-extrabold">
        <label htmlFor={id}>{t("pcs.addresses")}</label>
      </h2>
      <p id={`${id}-note`} className="mt-1 mb-2.5 text-[0.9375rem] text-muted">
        {t("pcs.addresses_text")}
      </p>
      <form onSubmit={(e) => void scan(e)} className="flex gap-2">
        <input
          id={id}
          aria-describedby={`${id}-note`}
          placeholder="10.0.5.0/24"
          title={t("pcs.addresses_hint")}
          value={text}
          onChange={(e) => setText(e.target.value)}
          className="h-11 min-w-0 flex-1 rounded-md border-[1.5px] border-field bg-white px-3"
        />
        <Button type="submit" kind="secondary" icon="search" disabled={working || (text.trim() === "" && ranges.length === 0)}>
          {working ? t("common.wait") : t("pcs.scan")}
        </Button>
      </form>
      <ul className="mt-2">
        {ranges.map((range) => (
          <li key={range} className="flex items-center justify-between border-b border-line py-0.5 font-mono text-[0.9375rem]">
            {range}
            <IconButton
              icon="x"
              label={t("pcs.addresses_remove", { range })}
              onClick={() => void run(() => save(ranges.filter((r) => r !== range)))}
            />
          </li>
        ))}
      </ul>
    </section>
  );
}
