import type { LoginStudent } from "@linor/proto";
import { Button, t, TextField } from "@linor/ui-kit";
import { useState, type FormEvent } from "react";
import { tryLogin, type LoginList } from "../api";

function reason(error: unknown): string {
  switch (error) {
    case "wrong_pin":
      return t("login.wrong_pin");
    case "locked":
      return t("login.locked");
    default:
      return t("login.failed");
  }
}

/** Class, then name, then PIN. The agent closes the window after a login. */
export function LoginView({ list }: { list: LoginList }) {
  const only = list.classes.length === 1 ? list.classes[0] : undefined;
  const [cls, setCls] = useState<string | undefined>(only);
  const [student, setStudent] = useState<LoginStudent>();
  const [pin, setPin] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  const enter = async (who: LoginStudent) => {
    setBusy(true);
    setError(undefined);
    try {
      await tryLogin(who.id, pin);
    } catch (e) {
      setError(reason(e));
      setPin("");
    }
    setBusy(false);
  };
  const choose = (who: LoginStudent) => {
    setStudent(who);
    setPin("");
    setError(undefined);
  };
  const back = () => {
    if (student) setStudent(undefined);
    else setCls(undefined);
    setError(undefined);
  };

  let step;
  if (student) {
    const submit = (e: FormEvent) => {
      e.preventDefault();
      void enter(student);
    };
    step = (
      <form className="w-72" onSubmit={submit}>
        <p className="mb-4 text-xl font-semibold break-words">{student.name}</p>
        {student.has_pin && (
          <TextField
            key={student.id}
            label={t("login.pin")}
            type="password"
            inputMode="numeric"
            autoComplete="off"
            autoFocus
            maxLength={12}
            value={pin}
            onChange={setPin}
          />
        )}
        {error !== undefined && (
          <p role="alert" className="mt-2 text-danger">
            {error}
          </p>
        )}
        <Button
          type="submit"
          className="mt-4 w-full py-2.5"
          disabled={busy || (student.has_pin && pin === "")}
        >
          {t("login.enter")}
        </Button>
      </form>
    );
  } else {
    const items =
      cls === undefined
        ? list.classes.map((c) => ({
            key: c,
            text: c === "" ? t("login.no_class") : c,
            onClick: () => setCls(c),
          }))
        : list.students
            .filter((s) => s.class === cls)
            .map((s) => ({ key: s.id, text: s.name, onClick: () => choose(s) }));
    step = (
      <>
        <h1 className="mb-5 text-2xl font-semibold">
          {cls === undefined ? t("login.class") : t("login.name")}
        </h1>
        <ul className="grid min-h-0 w-full max-w-4xl grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-2 overflow-y-auto p-1">
          {items.map(({ key, text, onClick }) => (
            <li key={key}>
              <Button kind="secondary" className="h-full w-full py-3 text-base" onClick={onClick}>
                {text}
              </Button>
            </li>
          ))}
        </ul>
      </>
    );
  }

  return (
    <main className="flex h-full flex-col items-center justify-center bg-ground p-10">
      {step}
      {(student !== undefined || (cls !== undefined && only === undefined)) && (
        <Button kind="secondary" className="mt-6" disabled={busy} onClick={back}>
          {t("common.back")}
        </Button>
      )}
    </main>
  );
}
