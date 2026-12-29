import { Button, Icon, Licenses, t, TextField } from "@linor/ui-kit";
import { useState, type ReactNode } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { dateText } from "../text";
import { LangField } from "../components/LangField";
import { PAGE, PageHead } from "../components/PageHead";

/** An empty field is the usual limit. */
const wrong = (speed: string) =>
  speed !== "" && !(/^\d{1,4}$/.test(speed) && +speed >= 1 && +speed <= 1000);

function Row({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="grid gap-x-10 gap-y-3 border-t border-line py-6 lg:grid-cols-[14rem_minmax(0,32rem)]">
      <h2 className="text-xl leading-tight font-extrabold">{title}</h2>
      <div className="flex flex-col items-start gap-4 *:w-full">{children}</div>
    </section>
  );
}

export function SettingsPage() {
  const { settings, status, run, refresh, notify } = useStore();
  const owner = status?.access === "owner";
  const [lang, setLang] = useState(settings.lang);
  const [name, setName] = useState(settings.my_name);

  const [speed, setSpeed] = useState(settings.demo_mbps?.toString() ?? "");
  const [netSpeed, setNetSpeed] = useState(settings.net_mbps?.toString() ?? "");

  const save = async () => {
    await run(async () => {
      await api.settingsSet({
        lang,
        my_name: name,
        demo_mbps: speed === "" ? null : Number(speed),
        net_mbps: netSpeed === "" ? null : Number(netSpeed),
      });
      await refresh();
      notify(t("settings.saved"));
    });
  };

  const saveDiag = () =>
    run(async () => {
      const path = await api.chooseDiagTarget();
      if (path === null) return;
      await api.diagSave(path);
      notify(t("settings.diag_saved"));
    });

  const renew = () =>
    run(async () => {
      const path = await api.choosePermitFile();
      if (path === null) return;
      await api.permitRenew(path);
      await refresh();
      // The permit brings the name.
      setName(useStore.getState().settings.my_name);
      notify(t("settings.permit_renewed"));
    });

  const version = status?.version ?? "";
  return (
    <main className={PAGE}>
      <PageHead title={t("settings.title")} />
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <Row title={t("settings.you")}>
          <TextField
            label={t("settings.my_name")}
            value={name}
            onChange={setName}
            maxLength={60}
            disabled={!owner}
            hint={t(owner ? "settings.my_name_locked" : "settings.my_name_permit")}
          />
          <LangField label={t("settings.lang")} value={lang} onChange={setLang} />
        </Row>
        <Row title={t("settings.speed")}>
          <TextField
            label={t("settings.demo_mbps")}
            value={speed}
            onChange={(text) => setSpeed(text.trim())}
            inputMode="numeric"
            hint={t("settings.demo_mbps_hint")}
            error={wrong(speed) ? t("settings.demo_mbps_wrong") : undefined}
          />
          <TextField
            label={t("settings.net_mbps")}
            value={netSpeed}
            onChange={(text) => setNetSpeed(text.trim())}
            inputMode="numeric"
            hint={t("settings.net_mbps_hint")}
            error={wrong(netSpeed) ? t("settings.demo_mbps_wrong") : undefined}
          />
          <div>
            <Button type="submit" disabled={name.trim() === "" || wrong(speed) || wrong(netSpeed)}>
              {t("common.save")}
            </Button>
          </div>
        </Row>
      </form>
      {!owner && (
        <Row title={t("settings.permit")}>
          {typeof status?.permit_until_ms === "number" && (
            <p>{t("settings.permit_until", { date: dateText(status.permit_until_ms) })}</p>
          )}
          <div>
            <Button kind="secondary" icon="key" onClick={() => void renew()}>
              {t("settings.permit_renew")}
            </Button>
          </div>
        </Row>
      )}
      <Row title={t("settings.help")}>
        <div>
          <Button kind="secondary" icon="file" onClick={() => void saveDiag()}>
            {t("settings.diag")}
          </Button>
          <p className="mt-2 text-xs text-muted">{t("settings.diag_hint")}</p>
        </div>
      </Row>
      <Row title={t("about.title")}>
        <div>
          <p className="flex items-center gap-2 font-semibold">
            <Icon name="shield" />
            {`Linor Teacher. ${t("about.version", { version })}`}
          </p>
          {status?.contact && <p className="mt-2 select-text">{t("about.contact", { contact: status.contact })}</p>}
          <Licenses load={() => import("../../../../THIRD_PARTY.md?raw")} />
        </div>
      </Row>
    </main>
  );
}
