import { Button, errorText, Icon, Mark, Screens, t, TextField, type IconName } from "@linor/ui-kit";
import { useCallback, useEffect, useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { TITLE } from "../components/EntryPage";
import { LangField } from "../components/LangField";
import { MIN_PASSWORD } from "../components/PasswordModal";
import { useRoomExport } from "../components/RoomPackage";
import { useStore } from "../store";

type Step = "choose" | "create" | "backup" | "room" | "package" | "join" | "restore" | "former";

/** The way of a new administrator. */
const WAY: Step[] = ["create", "backup", "room", "package"];
const BIG = "min-h-13! px-5.5! text-lg";

/** One step: its name and what is asked. */
function Sheet({ title, help, children }: { title: string; help?: string; children: ReactNode }) {
  return (
    <section className="max-w-xl animate-in">
      <h1 className={TITLE}>{title}</h1>
      {help !== undefined && <p className="mt-2.5 text-lg text-muted">{help}</p>}
      <div className="mt-6">{children}</div>
    </section>
  );
}

function Back({ onClick }: { onClick: () => void }) {
  return (
    <Button kind="secondary" className={BIG} onClick={onClick}>
      {t("common.back")}
    </Button>
  );
}

function Form({ title, help, action, disabled, onSubmit, onBack, children }: {
  title: string;
  help?: string;
  action: string;
  disabled: boolean;
  onSubmit: () => Promise<unknown>;
  onBack?: () => void;
  children: ReactNode;
}) {
  const [working, setWorking] = useState(false);
  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    setWorking(true);
    await onSubmit();
    setWorking(false);
  };
  return (
    <Sheet title={title} help={help}>
      <form onSubmit={(e) => void submit(e)}>
        <div className="space-y-4">{children}</div>
        <div className="mt-7 flex gap-2">
          <Button type="submit" className={BIG} disabled={disabled || working}>
            {working ? t("common.wait") : action}
            <Icon name="go" />
          </Button>
          {onBack && <Back onClick={onBack} />}
        </div>
      </form>
    </Sheet>
  );
}

/** What is done one after another. */
function Steps({ children }: { children: ReactNode }) {
  return <ol className="border-b border-line">{children}</ol>;
}

function StepRow({ n, text, children }: { n: number; text: string; children?: ReactNode }) {
  return (
    <li className="flex items-start gap-4.5 border-t border-line py-4">
      <strong aria-hidden className="w-6 shrink-0 font-tall text-4xl leading-none font-extrabold">
        {n}
      </strong>
      <div className="min-w-0 flex-1">
        <p className="text-lg font-semibold">{text}</p>
        {children !== undefined && <div className="mt-2.5">{children}</div>}
      </div>
    </li>
  );
}

export function CreateForm({ onDone, onBack }: { onDone: () => void; onBack: () => void }) {
  const run = useStore((s) => s.run);
  const [org, setOrg] = useState("");
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const mismatch = repeat !== "" && repeat !== password;
  // Told when the person has gone on to the next field.
  const short = repeat !== "" && password.length < MIN_PASSWORD;
  const ready =
    org.trim() !== "" && name.trim() !== "" && password.length >= MIN_PASSWORD && repeat === password;
  const create = async () => {
    if (await run(() => api.orgCreate(org, name, password))) onDone();
  };
  return (
    <Form title={t("wizard.create")} action={t("wizard.go_on")} disabled={!ready} onSubmit={create} onBack={onBack}>
      <TextField label={t("wizard.org_name")} value={org} onChange={setOrg} maxLength={80} autoFocus />
      <TextField label={t("wizard.my_name")} value={name} onChange={setName} maxLength={60} />
      <TextField
        label={t("admin.password")}
        type="password"
        value={password}
        onChange={setPassword}
        hint={t("wizard.password_hint")}
        error={short ? errorText("weak_password", { min: MIN_PASSWORD }) : undefined}
      />
      <TextField
        label={t("wizard.password_repeat")}
        type="password"
        value={repeat}
        onChange={setRepeat}
        error={mismatch && !short ? t("wizard.password_mismatch") : undefined}
      />
    </Form>
  );
}

function RestoreForm({ onDone, onBack }: { onDone: (former: string | null) => void; onBack: () => void }) {
  const run = useStore((s) => s.run);
  const [path, setPath] = useState("");
  const [password, setPassword] = useState("");
  const [name, setName] = useState("");
  const [wrong, setWrong] = useState(false);
  useEffect(() => {
    const stop = api.onFilesDropped((paths) => {
      const found = paths.find((p) => p.toLowerCase().endsWith(".lnrkey"));
      if (found !== undefined) setPath(found);
    });
    return () => void stop.then((f) => f());
  }, []);
  const choose = () =>
    run(async () => {
      const chosen = await api.chooseBackupSource();
      if (chosen !== null) setPath(chosen);
    });
  const restore = () =>
    run(async () => {
      setWrong(false);
      try {
        onDone(await api.orgRestore(path, password, name));
      } catch (e) {
        if (api.toAppError(e).code !== "wrong_password") throw e;
        setWrong(true);
      }
    });
  return (
    <Form
      title={t("wizard.restore")}
      action={t("wizard.restore_do")}
      disabled={path === "" || password === "" || name.trim() === ""}
      onSubmit={restore}
      onBack={onBack}
    >
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3 rounded-lg border-[1.5px] border-dashed border-field px-5 py-4">
        <Icon name="usb" className="size-6" />
        <p className="min-w-0 flex-1 basis-60 break-all select-text">
          {path === "" ? t("wizard.file_drop") : <strong>{path}</strong>}
        </p>
        <Button kind="secondary" icon="folder" onClick={() => void choose()}>
          {t("wizard.file_choose")}
        </Button>
      </div>
      <TextField
        label={t("admin.password")}
        type="password"
        value={password}
        onChange={(value) => {
          setPassword(value);
          setWrong(false);
        }}
        error={wrong ? t("wizard.wrong_password") : undefined}
      />
      <TextField label={t("wizard.my_name")} value={name} onChange={setName} maxLength={60} />
    </Form>
  );
}

/** The permit of a lost computer must not work any more (8.7.2). */
function FormerStep({ permit, onDone }: { permit: string; onDone: () => void }) {
  const run = useStore((s) => s.run);
  const [working, setWorking] = useState(false);
  const act = async (action: () => Promise<void>) => {
    setWorking(true);
    if (await run(action)) onDone();
    setWorking(false);
  };
  return (
    <Sheet title={t("wizard.former_title")} help={t("wizard.former_text")}>
      <div className="border-b border-line">
        <Choice disabled={working} title={t("wizard.former_yes")} onClick={() => void act(() => api.permitRevoke(permit))} />
        <Choice disabled={working} title={t("wizard.former_no")} onClick={() => void act(api.formerKeep)} />
      </div>
    </Sheet>
  );
}

/** The request goes to the administrator as a file, the permit comes back as another. */
function JoinStep({ onDone, onBack }: { onDone: () => void; onBack: () => void }) {
  const { status, settings, run, refresh } = useStore();
  // The request may have been written at an earlier start.
  const [asked, setAsked] = useState(status?.joining === true);
  const [name, setName] = useState(settings.my_name);
  const [working, setWorking] = useState(false);
  const act = async (action: () => Promise<void>) => {
    setWorking(true);
    await run(action);
    setWorking(false);
  };
  const ask = () =>
    act(async () => {
      const path = await api.chooseTeacherTarget(name.trim());
      if (path === null) return;
      await api.permitAsk(name, path);
      setAsked(true);
      await refresh();
    });
  const join = () =>
    act(async () => {
      const path = await api.choosePermitFile();
      if (path === null) return;
      await api.permitJoin(path);
      onDone();
    });
  return (
    <Sheet title={t("wizard.join")}>
      <TextField className="mb-6" label={t("wizard.my_name")} value={name} onChange={setName} maxLength={60} />
      <Steps>
        <StepRow n={1} text={t("wizard.join_1")}>
          <Button
            kind={asked ? "secondary" : "primary"}
            icon="file"
            disabled={working || name.trim() === ""}
            onClick={() => void ask()}
          >
            {t("wizard.file_save")}
          </Button>
          {asked && <p className="mt-2 text-ok">{t("wizard.asked")}</p>}
        </StepRow>
        <StepRow n={2} text={t("wizard.join_2")}>
          {asked && (
            <strong className="font-tall text-4xl leading-none font-extrabold tracking-wide break-all select-text">
              {status?.key_code}
            </strong>
          )}
        </StepRow>
        <StepRow n={3} text={t("wizard.join_3")}>
          <Button
            kind={asked ? "primary" : "secondary"}
            icon="key"
            disabled={working || !asked}
            onClick={() => void join()}
          >
            {t("wizard.join_load")}
          </Button>
        </StepRow>
      </Steps>
      <div className="mt-7">
        <Back onClick={onBack} />
      </div>
    </Sheet>
  );
}

function BackupStep({ onDone }: { onDone: () => void }) {
  const { run, refresh } = useStore();
  const [saved, setSaved] = useState<string>();
  const save = () =>
    run(async () => {
      const path = await api.chooseBackupTarget();
      if (path === null) return;
      await api.backupExport(path);
      setSaved(path);
      await refresh();
    });
  return (
    <Sheet title={t("wizard.backup_title")} help={t("wizard.backup_warning")}>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3 rounded-lg bg-ground px-5 py-4">
        <Icon name="usb" className="size-7" />
        <p className="min-w-0 flex-1 basis-55">
          <strong className="block break-all select-text">{saved ?? api.BACKUP_NAME}</strong>
          <span className="text-muted">{t("wizard.backup_where")}</span>
        </p>
        {saved === undefined ? (
          <Button onClick={() => void save()}>{t("wizard.file_save")}</Button>
        ) : (
          <span role="status" className="flex items-center gap-2 font-bold text-ok">
            <Icon name="check" /> {t("wizard.backup_done")}
          </span>
        )}
      </div>
      <Button className={`mt-7 ${BIG}`} disabled={saved === undefined} onClick={onDone}>
        {t("wizard.go_on")}
        <Icon name="go" />
      </Button>
    </Sheet>
  );
}

function RoomStep({ onDone }: { onDone: (room: { id: string; name: string }) => void }) {
  const run = useStore((s) => s.run);
  const [name, setName] = useState("");
  const create = () =>
    run(async () => {
      const id = await api.roomCreate(name);
      onDone({ id, name: name.trim() });
    });
  return (
    <Form
      title={t("wizard.room_title")}
      help={t("wizard.room_help")}
      action={t("rooms.create")}
      disabled={name.trim() === ""}
      onSubmit={create}
    >
      <TextField label={t("rooms.name")} value={name} onChange={setName} maxLength={40} autoFocus />
    </Form>
  );
}

function PackageStep({ room, onDone }: { room: { id: string; name: string }; onDone: () => void }) {
  const save = useRoomExport();
  return (
    <Sheet title={t("wizard.package_title")}>
      <Steps>
        <StepRow n={1} text={t("wizard.package_1")}>
          <Button kind="secondary" icon="usb" onClick={() => void save(room.id, room.name)}>
            {api.packageName(room.name)}
          </Button>
        </StepRow>
        <StepRow n={2} text={t("wizard.package_2")} />
        <StepRow n={3} text={t("wizard.package_3")} />
        <StepRow n={4} text={t("wizard.package_4")} />
      </Steps>
      <Button className={`mt-7 ${BIG}`} onClick={onDone}>
        {t("wizard.finish")}
        <Icon name="go" />
      </Button>
    </Sheet>
  );
}

function Choice({ icon, title, help, disabled, onClick }: {
  icon?: IconName;
  title: string;
  help?: string;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className="flex w-full items-center gap-5 border-t border-line px-3.5 py-5 text-left transition-colors hover:bg-ground disabled:opacity-45"
    >
      {icon && <Icon name={icon} className="size-7" />}
      <span className="min-w-0 flex-1">
        <span className="block text-xl font-extrabold">{title}</span>
        {help !== undefined && <span className="mt-0.5 block text-muted">{help}</span>}
      </span>
      <Icon name="go" className="size-6" />
    </button>
  );
}

/** First start: the organization, its backup and the first room. */
export function Wizard({ onDone }: { onDone: () => void }) {
  // The request was written at an earlier start: now the answer is awaited.
  const [step, setStep] = useState<Step>(() => (useStore.getState().status?.joining ? "join" : "choose"));
  const [room, setRoom] = useState<{ id: string; name: string }>();
  const [former, setFormer] = useState("");
  const { settings, run, refresh } = useStore();
  const back = useCallback(() => setStep("choose"), []);
  const setLang = (lang: string) =>
    run(async () => {
      await api.settingsSet({ ...settings, lang });
      await refresh();
    });
  // An error stays until it is closed, but the one of a finished step is not true any more.
  useEffect(() => () => useStore.setState({ notice: null, failure: null }), [step]);
  const at = WAY.indexOf(step);
  return (
    <main className="flex h-full bg-white">
      <div aria-hidden className="w-2/5 shrink-0 overflow-hidden max-lg:w-1/4">
        <Screens tone="blue" />
      </div>
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-18 py-13 max-lg:px-8 max-lg:py-8">
        <div className="mb-17 flex min-h-7 items-center gap-3 max-lg:mb-8">
          <Mark className="size-7" />
          <span className="text-xl font-extrabold">Linor</span>
          {at >= 0 && (
            <span
              role="img"
              aria-label={t("wizard.step", { step: at + 1, total: WAY.length })}
              className="ml-auto flex gap-1.5"
            >
              {WAY.map((name, i) => (
                <span key={name} className={`h-3 w-5 rounded-[1px] ${i <= at ? "bg-ink" : "border-[1.5px] border-field"}`} />
              ))}
            </span>
          )}
        </div>
        {step === "choose" && (
          <Sheet title={t("wizard.title")} help={t("wizard.who")}>
            <div className="border-b border-line">
              <Choice icon="person" title={t("wizard.teacher")} help={t("wizard.teacher_help")} onClick={() => setStep("join")} />
              <Choice icon="admin" title={t("wizard.admin")} help={t("wizard.admin_help")} onClick={() => setStep("create")} />
              <Choice icon="usb" title={t("wizard.backup")} help={t("wizard.backup_help")} onClick={() => setStep("restore")} />
            </div>
            <div className="mt-6 w-55">
              <LangField label={t("settings.lang")} value={settings.lang} onChange={(lang) => void setLang(lang)} />
            </div>
          </Sheet>
        )}
        {step === "create" && <CreateForm onDone={() => setStep("backup")} onBack={back} />}
        {step === "restore" && (
          <RestoreForm
            onBack={back}
            onDone={(permit) => {
              if (permit === null) return onDone();
              setFormer(permit);
              setStep("former");
            }}
          />
        )}
        {step === "former" && <FormerStep permit={former} onDone={onDone} />}
        {step === "join" && <JoinStep onDone={onDone} onBack={back} />}
        {step === "backup" && <BackupStep onDone={() => setStep("room")} />}
        {step === "room" && (
          <RoomStep
            onDone={(created) => {
              setRoom(created);
              setStep("package");
            }}
          />
        )}
        {step === "package" && room && <PackageStep room={room} onDone={onDone} />}
      </div>
    </main>
  );
}
