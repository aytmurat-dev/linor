import type { LoginStudent } from "@linor/proto";
import { Button, Icon, Screens, t } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState, type ReactNode, type SyntheticEvent } from "react";
import { loginTry } from "../api";
import { useLeft } from "../left";

const REASONS = { need_pin: "login.need_pin", wrong_pin: "login.wrong_pin" } as const;
const MIN_PIN = 4;
const MAX_PIN = 6;
/** So many classes have large tiles. */
const FEW = 9;
const HEAD = "font-tall text-[4.75rem] leading-none font-black";
const KEY = "flex h-13.5 items-center justify-center rounded-lg bg-white font-tall text-[2.125rem] font-extrabold transition-colors hover:bg-sunk active:bg-ink active:text-white disabled:pointer-events-none disabled:opacity-45";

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
    <div role="alert" className="mt-7 animate-pop">
      <strong role="timer" className="block font-tall text-[9.25rem] leading-[0.8] font-black tabular-nums">
        {left}
      </strong>
      <p className="mt-6 text-xl leading-snug font-extrabold">{t("login.locked")}</p>
      <p className="mt-2 text-[1.0625rem]">{t("login.locked_text")}</p>
    </div>
  );
}

/** Outside a lesson nobody knows the class yet. */
function Classes({ classes, onChoose }: { classes: string[]; onChoose: (cls: string) => void }) {
  const few = classes.length <= FEW;
  return (
    <>
      <h1 className={`mb-7 ${HEAD}`}>{t("login.which_class")}</h1>
      <div
        role="group"
        aria-label={t("login.class")}
        className={`-m-1 grid min-h-0 content-start gap-3 overflow-y-auto p-1 ${few ? "grid-cols-[repeat(auto-fill,minmax(15.625rem,1fr))]" : "grid-cols-[repeat(auto-fill,minmax(10rem,1fr))]"}`}
      >
        {classes.map((name) => (
          <button
            key={name}
            type="button"
            onClick={() => onChoose(name)}
            className={`rounded-md bg-ground px-6 text-left font-tall leading-none font-black whitespace-nowrap transition-colors hover:bg-link hover:text-white focus-visible:bg-link focus-visible:text-white ${few ? "h-47.5 text-[6.5rem]" : "h-25 text-[4rem]"}`}
          >
            {name}
          </button>
        ))}
      </div>
    </>
  );
}

/** Who are you? Class, name and PIN (7.3.3). In a lesson `classes` has only the class of the lesson. */
export function LoginView({ classes, students, hello }: {
  classes: string[];
  students: LoginStudent[];
  /** Who has just entered. */
  hello: string | null;
}) {
  const [chosenClass, setCls] = useState("");
  const [id, setId] = useState("");
  const [pin, setPin] = useState("");
  const [error, setError] = useState<string>();
  const [wait, setWait] = useState(0);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const unlock = useCallback(() => setWait(0), []);

  // The list may change while the window is open.
  const cls = classes.length === 1 ? classes[0] : classes.find((name) => name === chosenClass);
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
    <button key={digit} type="button" className={KEY} disabled={!student} onClick={() => type(pin + digit)}>
      {digit}
    </button>
  );

  const page = (main: ReactNode) => (
    <div className="flex h-full bg-white">
      <div aria-hidden className="w-[min(32.16vh,24vw)] shrink-0 overflow-hidden">
        <Screens tone="green" />
      </div>
      {main}
    </div>
  );
  if (hello !== null)
    return page(
      <main role="status" className="flex min-w-0 flex-1 animate-pop flex-col justify-center px-18 py-10">
        <h1 className="font-tall text-[clamp(4.5rem,11vw,12.5rem)] leading-[0.96] font-black tracking-[-0.01em] wrap-anywhere">
          {t("login.hello", { name: firstName(hello) })}
        </h1>
        <p className="mt-5 text-[1.625rem] leading-snug font-semibold">{t("login.opening")}</p>
      </main>,
    );
  if (cls === undefined)
    return page(
      <main className="flex min-w-0 flex-1 animate-pop flex-col px-12 pt-10 pb-8">
        <Classes classes={classes} onChoose={setCls} />
      </main>,
    );
  return page(
    <main className="flex min-w-0 flex-1 flex-col overflow-y-auto px-12 pt-10 pb-8">
      <div className="mb-7 flex flex-wrap items-center justify-between gap-x-8 gap-y-3">
        <h1 className={HEAD}>{t("login.question", { class: cls })}</h1>
        {classes.length > 1 && (
          <Button
            kind="secondary"
            icon="back"
            className="min-h-13 w-75 text-lg"
            onClick={() => {
              setCls("");
              choose("");
            }}
          >
            {t("login.other_class")}
          </Button>
        )}
      </div>
      <div className="flex min-h-0 flex-1 items-start gap-8">
        <div
          role="group"
          aria-label={t("login.name")}
          className="-m-1 grid max-h-full min-w-0 flex-1 grid-cols-[repeat(auto-fill,minmax(max(10rem,22%),1fr))] gap-1.5 overflow-y-auto p-1"
        >
          {students
            .filter((s) => s.class === cls)
            .map((s) => (
              <button
                key={s.id}
                type="button"
                aria-pressed={s.id === student?.id}
                onClick={() => choose(s.id)}
                className="min-h-16 rounded-lg bg-ground px-3 py-2 text-left text-[1.0625rem] leading-tight font-bold wrap-anywhere transition-colors hover:bg-sunk aria-pressed:bg-ink aria-pressed:text-white"
              >
                {s.name}
              </button>
            ))}
        </div>
        <section aria-label={t("login.pin")} className="min-h-126.5 w-75 shrink-0 rounded-md bg-ground px-6 pt-5.5 pb-6">
          <p className="min-h-14.5 text-2xl leading-tight font-extrabold wrap-anywhere">{student?.name ?? t("login.pick")}</p>
          {wait > 0 ? (
            <Locked seconds={wait} onEnd={unlock} />
          ) : (
            <form onSubmit={(e) => void submit(e)} className="flex flex-col gap-3.5">
              <div className={`flex h-7 items-end gap-3.5 ${error === undefined ? "" : "animate-[shake_.32s]"}`}>
                <span aria-hidden className="text-[1.0625rem] leading-none font-extrabold">
                  {t("login.pin")}
                </span>
                <span className="relative flex h-full flex-1 items-end gap-1.5">
                  {Array.from({ length: Math.max(MIN_PIN, pin.length) }, (_, i) => (
                    <span
                      key={i}
                      aria-hidden
                      className="size-6.5 origin-bottom bg-ink transition-transform duration-200"
                      style={{ transform: i < pin.length ? undefined : "scaleY(.14)" }}
                    />
                  ))}
                  {/* The squares above are its picture. A new student has a new one, so it takes the keyboard. */}
                  <input
                    key={student?.id}
                    ref={input}
                    aria-label={t("login.pin")}
                    aria-describedby="pin-hint"
                    aria-invalid={error !== undefined}
                    type="password"
                    inputMode="numeric"
                    autoComplete="off"
                    autoFocus={student !== undefined}
                    disabled={!student}
                    maxLength={MAX_PIN}
                    value={pin}
                    onChange={(e) => type(e.target.value)}
                    className="absolute inset-0 rounded-sm bg-transparent text-transparent caret-transparent selection:bg-transparent selection:text-transparent"
                  />
                </span>
              </div>
              <div className="grid grid-cols-3 gap-1.5">
                {["1", "2", "3", "4", "5", "6", "7", "8", "9"].map(key)}
                <span />
                {key("0")}
                <button
                  type="button"
                  aria-label={t("login.erase")}
                  className={KEY}
                  disabled={pin === ""}
                  onClick={() => type(pin.slice(0, -1))}
                >
                  <Icon name="erase" className="size-6.5" />
                </button>
              </div>
              <div className="min-h-10.5 text-[0.9375rem] leading-snug">
                {error !== undefined && (
                  <p role="alert" className="font-bold text-danger">
                    {error}
                  </p>
                )}
                <p id="pin-hint" className={error === undefined && student ? "text-muted" : "sr-only"}>
                  {t("login.pin_hint")}
                </p>
              </div>
              <Button type="submit" className="min-h-14 text-xl" disabled={!ready}>
                {t("login.enter")}
              </Button>
            </form>
          )}
        </section>
      </div>
    </main>,
  );
}
