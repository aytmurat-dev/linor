import { Button, t, TextField } from "@linor/ui-kit";
import { useState, type ReactNode } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { dateText } from "../text";
import { LangField } from "../components/LangField";
import { BackArrow, PAGE } from "../components/PageHead";
import { LicensesPage } from "./LicensesPage";

/** An empty field is the usual limit. */
const wrong = (speed: string) =>
  speed !== "" && !(/^\d{1,4}$/.test(speed) && +speed >= 1 && +speed <= 1000);

function Row({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className="grid gap-x-10 gap-y-3 border-t border-line py-7 lg:max-w-245 lg:grid-cols-[16.25rem_minmax(0,35rem)]">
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

  const [licenses, setLicenses] = useState(false);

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
  if (licenses) return <LicensesPage version={version} onBack={() => setLicenses(false)} />;
  return (
    <main className={PAGE}>
      <header className="mb-6 flex items-center gap-1.5">
        <BackArrow />
        <h1 className="text-[2rem] leading-tight font-extrabold tracking-tight">{t("settings.title")}</h1>
      </header>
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
        {!owner && (
          <Row title={t("settings.permit")}>
            <div>
              {typeof status?.permit_until_ms === "number" && (
                <p className="font-semibold">{t("settings.permit_until", { date: dateText(status.permit_until_ms) })}</p>
              )}
              <p className="text-sm text-muted">{t("settings.permit_help")}</p>
            </div>
            <div>
              <Button kind="secondary" icon="key" onClick={() => void renew()}>
                {t("settings.permit_renew")}
              </Button>
            </div>
          </Row>
        )}
        <Row title={t("settings.speed")}>
          <TextField
            label={t("settings.demo_mbps")}
            value={speed}
            placeholder={t("settings.speed_auto")}
            onChange={(text) => setSpeed(text.trim())}
            inputMode="numeric"
            hint={t("settings.demo_mbps_hint")}
            error={wrong(speed) ? t("settings.demo_mbps_wrong") : undefined}
          />
          <TextField
            label={t("settings.net_mbps")}
            value={netSpeed}
            placeholder={t("settings.speed_auto")}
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
      <Row title={t("settings.help")}>
        <div>
          <Button kind="secondary" icon="file" onClick={() => void saveDiag()}>
            {t("settings.diag")}
          </Button>
          <p className="mt-3 text-sm text-muted">{t("settings.diag_hint")}</p>
        </div>
        {status?.contact && <p className="select-text">{t("about.contact", { contact: status.contact })}</p>}
        <p>
          {`Linor Teacher ${version}. `}
          <button
            type="button"
            className="inline-flex min-h-10 items-center font-bold underline"
            onClick={() => setLicenses(true)}
          >
            {t("settings.licenses")}
          </button>
        </p>
      </Row>
    </main>
  );
}
