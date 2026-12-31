import type { LoginStudent } from "@linor/proto";
import { Button, Icon, Screens, Segments, t } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState, type SyntheticEvent } from "react";
import { loginTry } from "../api";
import { useLeft } from "../left";

const REASONS = { need_pin: "login.need_pin", wrong_pin: "login.wrong_pin" } as const;
const MIN_PIN = 4;
const MAX_PIN = 6;
const KEY = "flex h-14 items-center justify-center rounded-lg bg-ground font-tall text-[2.125rem] font-extrabold transition-colors hover:bg-sunk active:bg-ink active:text-white";

/** Most lists have the surname first, some have it last. */
const SURNAME = /(ov|ova|ev|eva|ов|ова|ев|ева)$/i;
const firstName = (name: string) => name.split(/\s+/).find((word) => !SURNAME.test(word)) ?? name;

/** Too many wrong PINs. */
function Locked({ seconds, onEnd }: { seconds: number; onEnd: () => void }) {
  const left = useLeft(seconds, seconds);
  useEffect(() => {
    if (left === 0) onEnd();
  }, [left, onEnd]);
  return (
    <div role="alert" className="animate-pop">
      <strong role="timer" className="block font-tall text-[8rem] leading-[0.8] font-black tabular-nums">
        {left}
      </strong>
      <p className="mt-4.5 text-xl leading-snug font-bold">{t("login.locked")}</p>
      <p className="mt-1.5 text-[1.0625rem]">{t("login.locked_text")}</p>
    </div>
  );
}

/** Who are you? Class, name and PIN (7.3.3). */
export function LoginView({ classes, students, hello }: {
  classes: string[];
  students: LoginStudent[];
  /** Who has just entered. */
  hello: string | null;
}) {
  const [chosenClass, setCls] = useState(classes[0] ?? "");
  const [id, setId] = useState("");
  const [pin, setPin] = useState("");
  const [error, setError] = useState<string>();
  const [wait, setWait] = useState(0);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const unlock = useCallback(() => setWait(0), []);

  // The list may change while the window is open.
  const cls = classes.includes(chosenClass) ? chosenClass : (classes[0] ?? "");
  const student = students.find((s) => s.id === id && s.class === cls);
  const ready = student !== undefined && (pin === "" || pin.length >= MIN_PIN) && !busy;
  const type = (text: string) => {
    setPin(text.replace(/\D/g, "").slice(0, MAX_PIN));
    setError(undefined);
  };
  const choose = (next: string) => {
    setId(next);
    setPin("");
    setError(undefined);
    setWait(0);
  };
  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (!ready) return;
    setBusy(true);
    setError(undefined);
    try {
      await loginTry(student.id, pin);
    } catch (reason) {
      const [code, seconds] = String(reason).split(" ");
      if (code === "locked") setWait(Number(seconds) || 60);
      else setError(t(REASONS[code as keyof typeof REASONS] ?? "login.failed"));
      setPin("");
      input.current?.focus();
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
        <section className="flex w-75 shrink-0 flex-col justify-center overflow-y-auto p-1">
          {hello !== null ? (
            <div role="status" className="animate-pop">
              <strong className="block font-tall text-6xl leading-[0.92] font-black break-words">
                {t("login.hello", { name: firstName(hello) })}
              </strong>
              <p className="mt-3 text-lg">{t("login.opening")}</p>
            </div>
          ) : !student ? (
            <p className="text-xl text-muted">{t("login.pick")}</p>
          ) : wait > 0 ? (
            <Locked seconds={wait} onEnd={unlock} />
          ) : (
            <form
              key={student.id}
              aria-label={t("login.pin")}
              onSubmit={(e) => void submit(e)}
              className="flex animate-pop flex-col gap-3.5"
            >
              <p className="text-[1.625rem] leading-tight font-extrabold break-words">{student.name}</p>
              <div className={`relative flex h-8.5 items-end gap-2.5 ${error === undefined ? "" : "animate-[shake_.32s]"}`}>
                {Array.from({ length: Math.max(MIN_PIN, pin.length) }, (_, i) => (
                  <span
                    key={i}
                    aria-hidden
                    className="size-7.5 origin-bottom bg-ink transition-transform duration-200"
                    style={{ transform: i < pin.length ? undefined : "scaleY(.14)" }}
                  />
                ))}
                {/* The squares above are its picture. */}
                <input
                  ref={input}
                  aria-label={t("login.pin")}
                  aria-describedby="pin-hint"
                  aria-invalid={error !== undefined}
                  type="password"
                  inputMode="numeric"
                  autoComplete="off"
                  autoFocus
                  maxLength={MAX_PIN}
                  value={pin}
                  onChange={(e) => type(e.target.value)}
                  className="absolute inset-0 rounded-sm bg-transparent text-transparent caret-transparent selection:bg-transparent selection:text-transparent"
                />
              </div>
              <div className="grid grid-cols-3 gap-1.5">
                {["1", "2", "3", "4", "5", "6", "7", "8", "9"].map(key)}
                <button type="button" aria-label={t("login.erase")} className={KEY} onClick={() => type(pin.slice(0, -1))}>
                  <Icon name="left" className="size-6" />
                </button>
                {key("0")}
              </div>
              {error !== undefined && (
                <p role="alert" className="font-bold text-danger">
                  {error}
                </p>
              )}
              <Button type="submit" className="min-h-14.5 text-xl" disabled={!ready}>
                {t("login.enter")}
              </Button>
              <p id="pin-hint" className="text-sm text-muted">
                {t("login.pin_hint")}
              </p>
            </form>
          )}
        </section>
      </main>
    </div>
  );
}
