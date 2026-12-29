import { Button, Note, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { PageHead } from "../components/PageHead";
import { useStore } from "../store";

const LOAD_EVERY_MS = 5000;

/** The relay and the rooms that may be reached over the internet (6.2.5-6.2.7). */
export function InternetTab() {
  const { run, notify } = useStore();
  const [info, setInfo] = useState<api.InternetInfo>();
  const [url, setUrl] = useState<string>();
  const [working, setWorking] = useState(false);

  const load = useCallback(() => run(async () => setInfo(await api.internetInfo())), [run]);
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), LOAD_EVERY_MS);
    return () => clearInterval(timer);
  }, [load]);
  if (!info) return null;

  const text = url ?? info.relay_url;
  const changed = text.trim() !== info.relay_url;
  const used = info.rooms.some((room) => room.on);
  const act = async (action: () => Promise<void>, done?: string) => {
    setWorking(true);
    if ((await run(action)) && done !== undefined) notify(done);
    await load();
    setWorking(false);
  };
  const save = () =>
    act(async () => {
      await api.internetSave(text);
      setUrl(undefined);
    });

  return (
    <div className="max-w-3xl">
      <PageHead title={t("admin.tab_internet")} help={t("internet.help")} />
      <div className="flex items-start gap-2">
        <TextField
          className="min-w-0 flex-1"
          label={`1. ${t("internet.relay")}`}
          value={text}
          onChange={setUrl}
          placeholder="https://relay.example.com"
          hint={t(used ? "internet.relay_used" : "internet.relay_hint")}
        />
        <Button
          kind="secondary"
          icon="refresh"
          className="mt-7"
          disabled={working || text.trim() === ""}
          onClick={() => void act(() => api.internetCheck(text), t("internet.check_ok"))}
        >
          {t(working ? "internet.checking" : "internet.check")}
        </Button>
        <Button className="mt-7" disabled={working || !changed || text.trim() === ""} onClick={() => void save()}>
          {t("common.save")}
        </Button>
      </div>
      <h2 className="mt-8 mb-2 text-[0.9375rem] font-semibold">{`2. ${t("internet.rooms")}`}</h2>
      <ul className="border-t border-line">
        {info.rooms.map((room) => (
          <li key={room.room_id} className="flex min-h-13 items-center justify-between gap-3 border-b border-line font-semibold">
            <Check
              label={room.name}
              on={room.on}
              disabled={working || (!room.on && (info.relay_url === "" || changed))}
              onChange={(on) => void act(() => api.internetSet(room.room_id, on))}
            />
            <span className="font-normal text-muted tabular-nums">
              {t("internet.synced", { count: room.synced, total: room.total })}
            </span>
          </li>
        ))}
      </ul>
      {info.rooms.length === 0 && <p className="mt-3 text-muted">{t("room.none")}</p>}
      <Note tone="blue" icon="wifi" role="note" className="mt-8">
        {t("internet.sync_hint")} {t("internet.export_again")}
      </Note>
    </div>
  );
}
