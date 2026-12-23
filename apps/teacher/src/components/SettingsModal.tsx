import { Button, type Lang, LANGS, SelectField, t, TextField, type TextKey } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { dateText } from "../text";
import { ConfirmModal } from "./ConfirmModal";

const LANG_NAMES: Record<Lang, TextKey> = {
  "uz-Latn": "lang.uz_latn",
  "uz-Cyrl": "lang.uz_cyrl",
  kaa: "lang.kaa",
  ru: "lang.ru",
};

/** An empty field is the usual limit. */
const wrong = (speed: string) =>
  speed !== "" && !(/^\d{1,4}$/.test(speed) && +speed >= 1 && +speed <= 1000);

export function SettingsModal({ onClose }: { onClose: () => void }) {
  const { settings, status, run, refresh, notify } = useStore();
  const owner = status?.access === "owner";
  const [lang, setLang] = useState(settings.lang);
  const [name, setName] = useState(settings.my_name);

  const [speed, setSpeed] = useState(settings.demo_mbps?.toString() ?? "");
  const [netSpeed, setNetSpeed] = useState(settings.net_mbps?.toString() ?? "");

  const save = async () => {
    onClose();
    await run(async () => {
      await api.settingsSet({
        lang,
        my_name: name,
        demo_mbps: speed === "" ? null : Number(speed),
        net_mbps: netSpeed === "" ? null : Number(netSpeed),
      });
      await refresh();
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
      onClose();
      await refresh();
      notify(t("settings.permit_renewed"));
    });

  return (
    <ConfirmModal
      title={t("settings.title")}
      action={t("common.save")}
      disabled={name.trim() === "" || wrong(speed) || wrong(netSpeed)}
      onConfirm={() => void save()}
      onClose={onClose}
    >
      <SelectField
        label={t("settings.lang")}
        value={lang}
        onChange={setLang}
        options={LANGS.map((l) => ({ value: l, text: t(LANG_NAMES[l]) }))}
      />
      <TextField
        className="mt-3"
        label={t("settings.my_name")}
        value={name}
        onChange={setName}
        maxLength={60}
        disabled={!owner}
        hint={t(owner ? "settings.my_name_locked" : "settings.my_name_permit")}
      />
      {!owner && (
        <div className="mt-3 flex items-center gap-3">
          <Button kind="secondary" onClick={() => void renew()}>
            {t("settings.permit_renew")}
          </Button>
          {typeof status?.permit_until_ms === "number" && (
            <span className="text-muted">
              {t("settings.permit_until", { date: dateText(status.permit_until_ms) })}
            </span>
          )}
        </div>
      )}
      <TextField
        className="mt-3"
        label={t("settings.demo_mbps")}
        value={speed}
        onChange={(text) => setSpeed(text.trim())}
        inputMode="numeric"
        hint={t("settings.demo_mbps_hint")}
        error={wrong(speed) ? t("settings.demo_mbps_wrong") : undefined}
      />
      <TextField
        className="mt-3"
        label={t("settings.net_mbps")}
        value={netSpeed}
        onChange={(text) => setNetSpeed(text.trim())}
        inputMode="numeric"
        hint={t("settings.net_mbps_hint")}
        error={wrong(netSpeed) ? t("settings.demo_mbps_wrong") : undefined}
      />
      <div className="mt-4">
        <Button kind="secondary" onClick={() => void saveDiag()}>
          {t("settings.diag")}
        </Button>
        <p className="mt-1 text-muted">{t("settings.diag_hint")}</p>
      </div>
    </ConfirmModal>
  );
}
