import { Button, Card, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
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
    <div className="max-w-2xl">
      <Card>
        <TextField
          label={t("internet.relay")}
          value={text}
          onChange={setUrl}
          placeholder="https://relay.example.com"
          hint={t(used ? "internet.relay_used" : "internet.relay_hint")}
        />
        <div className="mt-3 flex items-center gap-2">
          <Button disabled={working || !changed || text.trim() === ""} onClick={() => void save()}>
            {t("common.save")}
          </Button>
          <Button
            kind="secondary"
            disabled={working || text.trim() === ""}
            onClick={() => void act(() => api.internetCheck(text), t("internet.check_ok"))}
          >
            {t(working ? "internet.checking" : "internet.check")}
          </Button>
        </div>
      </Card>
      <Card className="mt-4">
        <h2 className="mb-2 font-semibold">{t("internet.rooms")}</h2>
        <ul className="divide-y divide-line">
          {info.rooms.map((room) => (
            <li key={room.room_id} className="flex items-center justify-between gap-3 py-2">
              <Check
                label={room.name}
                on={room.on}
                disabled={working || (!room.on && (info.relay_url === "" || changed))}
                onChange={(on) => void act(() => api.internetSet(room.room_id, on))}
              />
              <span className="text-muted tabular-nums">
                {t("internet.synced", { count: room.synced, total: room.total })}
              </span>
            </li>
          ))}
        </ul>
        {info.rooms.length === 0 && <p className="text-muted">{t("room.none")}</p>}
        <p className="mt-3 text-xs text-muted">{t("internet.sync_hint")}</p>
        <p role="note" className="mt-2 rounded-md bg-warn/10 p-3 text-warn">
          {t("internet.export_again")}
        </p>
      </Card>
    </div>
  );
}
