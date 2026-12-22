import { LANGS, t, TextField, type TextKey } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { SelectField } from "./SelectField";

export function SettingsModal({ onClose }: { onClose: () => void }) {
  const { settings, run, refresh } = useStore();
  const [lang, setLang] = useState(settings.lang);
  const [name, setName] = useState(settings.my_name);

  const save = async () => {
    onClose();
    await run(async () => {
      await api.settingsSet({ lang, my_name: name });
      await refresh();
    });
  };

  return (
    <ConfirmModal
      title={t("settings.title")}
      action={t("common.save")}
      disabled={name.trim() === ""}
      onConfirm={() => void save()}
      onClose={onClose}
    >
      <SelectField
        label={t("settings.lang")}
        value={lang}
        onChange={setLang}
        options={LANGS.map((l) => ({ value: l, text: t(`lang.${l}` satisfies TextKey) }))}
      />
      <TextField
        className="mt-3"
        label={t("settings.my_name")}
        value={name}
        onChange={setName}
        maxLength={60}
        hint={t("settings.my_name_locked")}
      />
    </ConfirmModal>
  );
}
