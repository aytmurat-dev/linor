import { Button, t } from "@linor/ui-kit";
import { useEffect, useId, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";

/** Addresses of a room that broadcast does not reach (1.9.17). */
export function ScanRanges({ roomId }: { roomId: string }) {
  const { run, notify } = useStore();
  const id = useId();
  const [saved, setSaved] = useState("");
  const [text, setText] = useState("");
  const [working, setWorking] = useState(false);

  useEffect(() => {
    void run(async () => {
      const lines = (await api.scanRangesGet(roomId)).join("\n");
      setSaved(lines);
      setText(lines);
    });
  }, [roomId, run]);

  const save = () => {
    const ranges = text.split(/[\n,;]/).map((s) => s.trim()).filter((s) => s !== "");
    return run(async () => {
      await api.scanRangesSet(roomId, ranges);
      setSaved(ranges.join("\n"));
      setText(ranges.join("\n"));
    });
  };
  const scan = async () => {
    setWorking(true);
    await run(async () => {
      await api.scanNow(roomId);
      notify(t("pcs.scan_done"));
    });
    setWorking(false);
  };
  const changed = text !== saved;
  return (
    <div className="mt-7 max-w-xl">
      <label htmlFor={id} className="mb-1.5 block font-bold">
        {t("pcs.addresses")}
      </label>
      <textarea
        id={id}
        rows={2}
        value={text}
        onChange={(e) => setText(e.target.value)}
        className="w-full rounded-md border-[1.5px] border-field bg-white px-3 py-2 font-mono"
      />
      <p className="mb-2 text-xs text-muted">{t("pcs.addresses_hint")}</p>
      <div className="flex gap-2">
        <Button kind="secondary" small disabled={!changed} onClick={() => void save()}>
          {t("common.save")}
        </Button>
        <Button
          kind="secondary"
          small
          icon="search"
          disabled={changed || saved === "" || working}
          onClick={() => void scan()}
        >
          {working ? t("common.wait") : t("pcs.scan")}
        </Button>
      </div>
    </div>
  );
}
