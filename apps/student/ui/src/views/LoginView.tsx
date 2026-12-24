import type { LoginStudent } from "@linor/proto";
import { Button, SelectField, t, TextField } from "@linor/ui-kit";
import { useState, type SyntheticEvent } from "react";
import { loginTry } from "../api";

const REASONS = { need_pin: "login.need_pin", wrong_pin: "login.wrong_pin", locked: "login.locked" } as const;

/** Who are you? Class, name and PIN (7.3.3). */
export function LoginView({ classes, students }: { classes: string[]; students: LoginStudent[] }) {
  const [cls, setCls] = useState("");
  const [id, setId] = useState("");
  const [pin, setPin] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  // The list may change while the window is open.
  const student = students.find((s) => s.id === id && s.class === cls);
  const ready = student !== undefined && (pin === "" || pin.length >= 4) && !busy;
  const choose = (next: string) => {
    setId(next);
    setPin("");
    setError(undefined);
  };
  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (!ready) return;
    setBusy(true);
    setError(undefined);
    try {
      await loginTry(student.id, pin);
    } catch (reason) {
      setError(t(REASONS[reason as keyof typeof REASONS] ?? "login.failed"));
      setPin("");
    }
    setBusy(false);
  };
  const empty = { value: "", text: t("login.choose") };

  return (
    <main className="flex h-full items-center justify-center bg-ground p-6">
      <form
        onSubmit={(e) => void submit(e)}
        className="flex w-full max-w-sm flex-col gap-4 rounded-lg bg-white p-6 shadow-xl"
      >
        <h1 className="text-xl font-semibold">{t("login.title")}</h1>
        <SelectField
          label={t("login.class")}
          value={cls}
          onChange={(next) => {
            setCls(next);
            choose("");
          }}
          options={[empty, ...classes.map((name) => ({ value: name, text: name }))]}
        />
        <SelectField
          label={t("login.name")}
          value={student ? id : ""}
          disabled={cls === ""}
          onChange={choose}
          options={[
            empty,
            ...students.filter((s) => s.class === cls).map((s) => ({ value: s.id, text: s.name })),
          ]}
        />
        {student && (
          <TextField
            label={t("login.pin")}
            hint={t("login.pin_hint")}
            type="password"
            inputMode="numeric"
            autoComplete="off"
            maxLength={6}
            value={pin}
            onChange={(text) => setPin(text.replace(/\D/g, ""))}
          />
        )}
        {error !== undefined && (
          <p role="alert" className="text-danger">
            {error}
          </p>
        )}
        <Button type="submit" disabled={!ready}>
          {t("login.enter")}
        </Button>
      </form>
    </main>
  );
}
