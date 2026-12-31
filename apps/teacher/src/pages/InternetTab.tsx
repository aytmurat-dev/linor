import { Button, Desks, errorText, Icon, Note, t } from "@linor/ui-kit";
import { useCallback, useEffect, useId, useState } from "react";
import * as api from "../api";
import { Check } from "../components/Check";
import { PageHead } from "../components/PageHead";
import { useStore } from "../store";

const LOAD_EVERY_MS = 5000;

/** What the check said about the address that stands in the field. */
type Checked = "checking" | "ok" | { error: string };

/** The relay and the rooms that may be reached over the internet (6.2.5-6.2.7). */
export function InternetTab() {
  const run = useStore((s) => s.run);
  const id = useId();
  const [info, setInfo] = useState<api.InternetInfo>();
  const [url, setUrl] = useState<string>();
  const [checked, setChecked] = useState<Checked>();
  const [working, setWorking] = useState(false);

  const load = useCallback(() => run(async () => setInfo(await api.internetInfo())), [run]);
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), LOAD_EVERY_MS);
    return () => clearInterval(timer);
  }, [load]);
  if (!info) return null;

  const text = url ?? info.relay_url;
  const empty = text.trim() === "";
  const changed = text.trim() !== info.relay_url;
  const act = async (action: () => Promise<void>) => {
    setWorking(true);
    await run(action);
    await load();
    setWorking(false);
  };
  const check = async () => {
    setChecked("checking");
    let failure: string | undefined;
    const answered = await run(async () => {
      try {
        await api.internetCheck(text);
      } catch (e) {
        const { code, params } = api.toAppError(e);
        // The password is asked first.
        if (code === "admin_locked") throw e;
        failure = errorText(code, params);
      }
    });
    setChecked(!answered ? undefined : failure === undefined ? "ok" : { error: failure });
  };
  const save = () =>
    act(async () => {
      await api.internetSave(text);
      setUrl(undefined);
    });

  return (
    <div className="max-w-3xl">
      <PageHead title={t("internet.title")} help={t("internet.help")} />
      <label htmlFor={id} className="mb-2 block font-semibold">{`1. ${t("internet.relay")}`}</label>
      <div className="flex flex-wrap gap-2">
        <input
          id={id}
          aria-describedby={`${id}-state`}
          placeholder="https://relay.example.com"
          value={text}
          onChange={(e) => {
            setUrl(e.target.value);
            setChecked(undefined);
          }}
          className="h-11 min-w-0 flex-1 basis-70 rounded-md border-[1.5px] border-field bg-white px-3"
        />
        <Button kind="secondary" icon="refresh" disabled={checked === "checking" || empty} onClick={() => void check()}>
          {t("internet.check")}
        </Button>
        <Button disabled={working || !changed || empty} onClick={() => void save()}>
          {t("common.save")}
        </Button>
      </div>
      <p id={`${id}-state`} role="status" className="mt-2.5 flex min-h-6 items-center gap-2 font-semibold">
        {checked === "checking" ? (
          t("internet.checking")
        ) : checked === "ok" ? (
          <span className="flex items-center gap-2 text-ok">
            <Icon name="check" /> {t("internet.check_ok")}
          </span>
        ) : checked ? (
          <span className="flex items-center gap-2 text-danger">
            <Icon name="warn" /> {checked.error}
          </span>
        ) : (
          <span className="font-normal text-muted">
            {!empty && changed ? t("internet.changed") : info.relay_url === "" ? t("internet.relay_hint") : ""}
          </span>
        )}
      </p>
      <h2 className="mt-7 mb-2 font-semibold">{`2. ${t("internet.rooms")}`}</h2>
      <ul className="border-t border-line">
        {info.rooms.map((room) => (
          <li key={room.room_id} className="flex min-h-14 items-center justify-between gap-4 border-b border-line py-2 text-lg font-bold">
            <Check
              label={room.name}
              on={room.on}
              disabled={working || (!room.on && (info.relay_url === "" || changed))}
              onChange={(on) => void act(() => api.internetSet(room.room_id, on))}
            />
            <span className="flex items-center gap-3 text-base font-normal tabular-nums">
              {room.on || room.synced < room.total ? (
                <>
                  <span aria-hidden>
                    <Desks on={Array.from({ length: room.total }, (_, i) => i < room.synced)} label="" className="h-2" />
                  </span>
                  <span className="w-34">{t("internet.synced", { count: room.synced, total: room.total })}</span>
                </>
              ) : (
                <span className="text-muted">{t("internet.lan_only")}</span>
              )}
            </span>
          </li>
        ))}
      </ul>
      {info.rooms.length === 0 && <p className="mt-3 text-muted">{t("rooms.empty_title")}</p>}
      <Note tone="blue" icon="wifi" role="note" className="mt-8">
        {t("internet.sync_hint")} {t("internet.export_again")}
      </Note>
    </div>
  );
}
