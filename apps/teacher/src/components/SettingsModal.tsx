import { LANGS, t, TextField, type Lang, type TextKey } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { SelectField } from "./SelectField";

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
  const { settings, run, refresh } = useStore();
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
        hint={t("settings.my_name_locked")}
      />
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
    </ConfirmModal>
  );
}
