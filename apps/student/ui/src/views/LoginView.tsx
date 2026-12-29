import type { LoginStudent } from "@linor/proto";
import { Button, Icon, Screens, Segments, t, TextField } from "@linor/ui-kit";
import { useState, type SyntheticEvent } from "react";
import { loginTry } from "../api";

const REASONS = { need_pin: "login.need_pin", wrong_pin: "login.wrong_pin", locked: "login.locked" } as const;
const MAX_PIN = 6;
const KEY = "flex h-14 items-center justify-center rounded-lg bg-ground font-tall text-3xl font-extrabold hover:bg-sunk";

/** Who are you? Class, name and PIN (7.3.3). */
export function LoginView({ classes, students }: { classes: string[]; students: LoginStudent[] }) {
  const [chosenClass, setCls] = useState(classes[0] ?? "");
  const [id, setId] = useState("");
  const [pin, setPin] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  // The list may change while the window is open.
  const cls = classes.includes(chosenClass) ? chosenClass : (classes[0] ?? "");
  const student = students.find((s) => s.id === id && s.class === cls);
  const ready = student !== undefined && (pin === "" || pin.length >= 4) && !busy;
  const type = (text: string) => setPin(text.replace(/\D/g, "").slice(0, MAX_PIN));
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
  const key = (digit: string) => (
    <button key={digit} type="button" className={KEY} onClick={() => type(pin + digit)}>
      {digit}
    </button>
  );

  return (
    <div className="flex h-full bg-white">
      <div aria-hidden className="w-[18%] shrink-0 overflow-hidden max-lg:w-24">
        <Screens tone="green" />
      </div>
      <main className="flex min-w-0 flex-1 gap-12 px-12 pt-11 pb-8 max-lg:gap-6 max-lg:px-6">
        <section className="flex min-h-0 min-w-0 flex-1 flex-col items-start">
          <h1 className="mb-6 font-tall text-7xl leading-[0.9] font-black">{t("login.question")}</h1>
          <Segments
            label={t("login.class")}
            value={cls}
            options={classes.map((name) => ({ value: name, text: name }))}
            onChange={(next) => {
              setCls(next);
              choose("");
            }}
          />
          <div
            role="group"
            aria-label={t("login.name")}
            className="mt-5 grid min-h-0 w-full grid-cols-[repeat(auto-fill,minmax(11.75rem,1fr))] content-start gap-1.5 overflow-y-auto p-1"
          >
            {students
              .filter((s) => s.class === cls)
              .map((s) => (
                <button
                  key={s.id}
                  type="button"
                  aria-pressed={s.id === student?.id}
                  onClick={() => choose(s.id)}
                  className="min-h-14 rounded-lg bg-ground px-3.5 py-2 text-left text-[1.0625rem] leading-tight font-bold break-words transition-colors hover:bg-sunk aria-pressed:bg-ink aria-pressed:text-white"
                >
                  {s.name}
                </button>
              ))}
          </div>
        </section>
        <form
          key={student?.id}
          aria-label={t("login.pin")}
          onSubmit={(e) => void submit(e)}
          className="flex w-75 shrink-0 flex-col justify-center gap-3.5 overflow-y-auto p-1"
        >
          {student ? (
            <>
              <p className="text-2xl leading-tight font-extrabold break-words">{student.name}</p>
              <TextField
                label={t("login.pin")}
                hint={t("login.pin_hint")}
                type="password"
                inputMode="numeric"
                autoComplete="off"
                autoFocus
                maxLength={MAX_PIN}
                value={pin}
                onChange={type}
              />
              <div className="grid grid-cols-3 gap-1.5">
                {["1", "2", "3", "4", "5", "6", "7", "8", "9"].map(key)}
                <button type="button" aria-label={t("login.erase")} className={KEY} onClick={() => setPin(pin.slice(0, -1))}>
                  <Icon name="left" className="size-6" />
                </button>
                {key("0")}
              </div>
              {error !== undefined && (
                <p role="alert" className="font-bold text-danger">
                  {error}
                </p>
              )}
              <Button type="submit" className="min-h-14 text-xl" disabled={!ready}>
                {t("login.enter")}
              </Button>
            </>
          ) : (
            <p className="text-xl text-muted">{t("login.pick")}</p>
          )}
        </form>
      </main>
    </div>
  );
}
