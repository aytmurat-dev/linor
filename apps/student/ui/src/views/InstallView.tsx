import type { InstallStep } from "@linor/proto";
import { Button, Icon, t, type TextKey } from "@linor/ui-kit";
import { useEffect, useState, type ReactNode, type SyntheticEvent } from "react";
import { installAsk, installCancel, installClose, installCode, type Install } from "../api";
import { useLeft } from "../left";

const CODE_LENGTH = 8;

/** Reasons of the agent. */
const REFUSALS: Partial<Record<string, TextKey>> = {
  off: "install.err_off",
  no_recovery: "install.err_not_ready",
  frozen: "install.err_frozen",
  exam: "install.err_exam",
  name: "install.err_name",
  type: "install.err_type",
  too_large: "install.err_too_large",
  disk: "install.err_disk",
  busy: "install.err_busy",
  pause: "install.err_pause",
  cancelled: "install.err_cancelled",
  bad_code: "install.err_bad_code",
  no_code: "install.err_no_code",
  wrong_code: "install.err_wrong_code",
};

function refusal(reason: unknown): string {
  const [code = "", count = "0"] = String(reason).split(" ");
  return t(REFUSALS[code] ?? "install.err_other", { count });
}

/** `XXXX-XXXX`, however it was typed. */
function codeText(text: string): string {
  const code = text.toUpperCase().replace(/[^A-Z0-9]/g, "").slice(0, CODE_LENGTH);
  return code.length > 4 ? `${code.slice(0, 4)}-${code.slice(4)}` : code;
}

function Page({ title, icon, buttons, children }: {
  title: string;
  icon?: ReactNode;
  buttons: ReactNode;
  children: ReactNode;
}) {
  return (
    <main className="flex h-full flex-col gap-3.5 bg-white px-7 py-6.5">
      {icon}
      <h1 className="text-[1.5625rem] leading-tight font-extrabold break-words">{title}</h1>
      <div className="flex min-h-0 flex-col gap-3.5 overflow-y-auto">{children}</div>
      <div className="mt-auto flex shrink-0 flex-wrap gap-2">{buttons}</div>
    </main>
  );
}

function FileBox({ name, size }: { name: string; size?: number }) {
  return (
    <div className="flex items-center gap-3 rounded-md bg-ground px-3.5 py-3">
      <Icon name="file" className="size-6" />
      <span className="min-w-0">
        <strong className="block break-words">{name}</strong>
        {size !== undefined && (
          <span className="text-sm text-muted">{t("install.size", { mb: Math.max(1, Math.round(size / 1_048_576)) })}</span>
        )}
      </span>
    </div>
  );
}

/** Nobody knows how far an installer is. */
const Busy = ({ label }: { label: string }) => (
  <div role="progressbar" aria-label={label} className="h-2.5 shrink-0 overflow-hidden rounded-sm bg-sunk">
    <span className="block h-full w-2/5 animate-[slide_1.6s_ease-in-out_infinite_alternate] bg-link" />
  </div>
);

const Close = ({ kind = "primary" }: { kind?: "primary" | "secondary" }) => (
  <Button kind={kind} onClick={installClose}>
    {t("common.close")}
  </Button>
);

function Choose({ sending }: { sending: string | null }) {
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const choose = async () => {
    setBusy(true);
    setError(undefined);
    try {
      await installAsk();
    } catch (reason) {
      setError(refusal(reason));
    }
    setBusy(false);
  };
  if (sending !== null)
    return (
      <Page title={t("install.sending")} buttons={<Close kind="secondary" />}>
        <FileBox name={sending} />
        <Busy label={t("install.sending")} />
        <p>{t("install.sending_text")}</p>
      </Page>
    );
  return (
    <Page
      title={t("install.title")}
      buttons={
        <>
          <Button icon="file" disabled={busy} onClick={() => void choose()}>
            {t("install.choose")}
          </Button>
          <Close kind="secondary" />
        </>
      }
    >
      <p>{t("install.help")}</p>
      {error !== undefined && (
        <p role="alert" className="font-bold text-danger">
          {error}
        </p>
      )}
    </Page>
  );
}

function CodeForm({ install, onBack }: { install: Install; onBack: () => void }) {
  const [code, setCode] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(undefined);
    try {
      await installCode(code);
    } catch (reason) {
      setError(refusal(reason));
      setBusy(false);
    }
  };
  return (
    <form className="h-full" onSubmit={(e) => void submit(e)}>
      <Page
        title={t("install.code_title")}
        buttons={
          <>
            <Button type="submit" disabled={busy || code.length <= CODE_LENGTH}>
              {t("install.do")}
            </Button>
            <Button kind="secondary" onClick={onBack}>
              {t("common.back")}
            </Button>
          </>
        }
      >
        <FileBox name={install.file} size={install.size} />
        <label className="block shrink-0 p-1 font-semibold">
          {t("install.code_label")}
          <input
            autoFocus
            autoComplete="off"
            spellCheck={false}
            aria-invalid={error !== undefined}
            className="mt-1.5 h-15 w-full rounded-md border-2 border-ink px-3.5 text-[2rem] font-extrabold tracking-[0.08em]"
            value={code}
            onChange={(e) => {
              setCode(codeText(e.target.value));
              setError(undefined);
            }}
          />
        </label>
        {error !== undefined && (
          <p role="alert" className="font-bold text-danger">
            {error}
          </p>
        )}
      </Page>
    </form>
  );
}

function Waiting({ install, onCode }: { install: Install; onCode: () => void }) {
  const left = useLeft(install, 0, install.ends_ms) ?? 0;
  return (
    <Page
      title={t("install.waiting")}
      buttons={
        <>
          <Button kind="secondary" icon="key" onClick={onCode}>
            {t("install.have_code")}
          </Button>
          <Button kind="bare" onClick={installCancel}>
            {t("common.cancel")}
          </Button>
        </>
      }
    >
      <FileBox name={install.file} size={install.size} />
      <p>{t("install.waiting_text", { count: Math.max(1, Math.ceil(left / 60)) })}</p>
    </Page>
  );
}

const Bad = <Icon name="ban" className="size-12 text-danger" />;
/** Codes of `JobState::Failed`. */
const FAILURES: Partial<Record<string, TextKey>> = {
  timeout: "install.fail_timeout",
  no_change: "install.fail_no_change",
};

/** The last word about the request. */
function End({ install }: { install: Install }) {
  const { step, file, text, exit, left_s } = install;
  const title: Partial<Record<InstallStep, string>> = {
    done: t("install.done", { name: text || file }),
    reboot: t("install.done", { name: text || file }),
    failed: t("install.failed"),
    expired: t("install.expired"),
    tries: t("install.tries"),
  };
  const good = step === "done" || step === "reboot";
  const again = left_s > 0 && <p className="text-muted">{t("install.again", { count: Math.ceil(left_s / 60) })}</p>;
  return (
    <Page
      title={title[step] ?? t("install.refused")}
      icon={good ? <Icon name="check" className="size-13 text-green" /> : Bad}
      buttons={<Close />}
    >
      {step === "done" && <p>{t("install.done_text")}</p>}
      {step === "reboot" && <p>{t("install.reboot_text")}</p>}
      {step === "failed" && <p>{exit !== null ? t("install.fail_exit", { code: exit }) : t(FAILURES[text] ?? "install.fail_other")}</p>}
      {step === "expired" && <p>{t("install.expired_text")}</p>}
      {step === "tries" && <p>{t("install.tries_text")}</p>}
      {step === "refused" && text !== "" && <p className="break-words">{t("install.reason", { text })}</p>}
      {again}
    </Page>
  );
}

/** A program that the student wants to install (12.3). */
export function InstallView({ install, sending }: { install: Install | null; sending: string | null }) {
  const [typing, setTyping] = useState(false);
  const step = install?.step;
  useEffect(() => {
    // The administrator has just given a code.
    setTyping(step === "code");
  }, [step]);
  if (install === null || step === undefined) return <Choose sending={sending} />;
  if (step === "installing")
    return (
      <Page title={t("install.installing")} buttons={<Close kind="secondary" />}>
        <FileBox name={install.file} size={install.size} />
        <Busy label={t("install.installing")} />
        <p>{t("install.installing_text")}</p>
      </Page>
    );
  if (step === "waiting" || step === "code")
    return typing ? (
      <CodeForm install={install} onBack={() => setTyping(false)} />
    ) : (
      <Waiting install={install} onCode={() => setTyping(true)} />
    );
  return <End install={install} />;
}
