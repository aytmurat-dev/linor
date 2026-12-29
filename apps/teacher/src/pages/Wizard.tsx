import { Button, Icon, Mark, Note, Screens, t, TextField, type IconName } from "@linor/ui-kit";
import { useEffect, useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { BackupButton } from "../components/BackupButton";
import { MIN_PASSWORD } from "../components/PasswordModal";
import { RoomPackage } from "../components/RoomPackage";
import { useStore } from "../store";

type Step = "choose" | "create" | "ask" | "join" | "restore" | "former" | "backup" | "room" | "package";

/** One step: its name in tall letters and what is asked. */
function Sheet({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="max-w-lg animate-in">
      <h1 className="mb-6 font-tall text-6xl leading-[0.95] font-extrabold text-balance">{title}</h1>
      {children}
    </section>
  );
}

function Form({ title, action, disabled, onSubmit, onBack, children }: {
  title: string;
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
    <Sheet title={title}>
      <form onSubmit={(e) => void submit(e)}>
        <div className="space-y-4">{children}</div>
        <div className="mt-7 flex gap-2">
          <Button type="submit" disabled={disabled || working}>
            {working ? t("common.wait") : action}
          </Button>
          {onBack && (
            <Button kind="bare" icon="back" onClick={onBack}>
              {t("common.back")}
            </Button>
          )}
        </div>
      </form>
    </Sheet>
  );
}

export function CreateForm({ onDone, onBack }: { onDone: () => void; onBack: () => void }) {
  const run = useStore((s) => s.run);
  const [org, setOrg] = useState("");
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const mismatch = repeat !== "" && repeat !== password;
  const ready =
    org.trim() !== "" && name.trim() !== "" && password.length >= MIN_PASSWORD && repeat === password;
  const create = async () => {
    if (await run(() => api.orgCreate(org, name, password))) onDone();
  };
  return (
    <Form title={t("wizard.create")} action={t("common.next")} disabled={!ready} onSubmit={create} onBack={onBack}>
      <TextField label={t("wizard.org_name")} value={org} onChange={setOrg} maxLength={80} autoFocus />
      <TextField label={t("wizard.my_name")} value={name} onChange={setName} maxLength={60} />
      <TextField
        label={t("admin.password")}
        type="password"
        value={password}
        onChange={setPassword}
        hint={t("wizard.password_hint")}
      />
      <TextField
        label={t("wizard.password_repeat")}
        type="password"
        value={repeat}
        onChange={setRepeat}
        error={mismatch ? t("wizard.password_mismatch") : undefined}
      />
    </Form>
  );
}

function RestoreForm({ onDone, onBack }: { onDone: (former: string | null) => void; onBack: () => void }) {
  const run = useStore((s) => s.run);
  const [path, setPath] = useState("");
  const [password, setPassword] = useState("");
  const [name, setName] = useState("");
  const choose = () =>
    run(async () => {
      const chosen = await api.chooseBackupSource();
      if (chosen !== null) setPath(chosen);
    });
  const restore = async () => {
    let former: string | null = null;
    const ok = await run(async () => {
      former = await api.orgRestore(path, password, name);
    });
    if (ok) onDone(former);
  };
  return (
    <Form
      title={t("wizard.restore")}
      action={t("wizard.restore")}
      disabled={path === "" || password === "" || name.trim() === ""}
      onSubmit={restore}
      onBack={onBack}
    >
      <div className="flex items-end gap-2">
        <TextField className="flex-1" label={t("wizard.file")} value={path} onChange={setPath} readOnly />
        <Button kind="secondary" onClick={() => void choose()}>
          {t("wizard.file_choose")}
        </Button>
      </div>
      <TextField label={t("admin.password")} type="password" value={password} onChange={setPassword} />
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
    <Sheet title={t("wizard.former_title")}>
      <p>{t("wizard.former_text")}</p>
      <div className="mt-7 flex gap-2">
        <Button disabled={working} onClick={() => void act(() => api.permitRevoke(permit))}>
          {t("wizard.former_yes")}
        </Button>
        <Button kind="secondary" disabled={working} onClick={() => void act(api.formerKeep)}>
          {t("wizard.former_no")}
        </Button>
      </div>
    </Sheet>
  );
}

/** The request goes to the administrator as a file. */
function AskForm({ onDone, onBack }: { onDone: () => void; onBack: () => void }) {
  const { settings, run } = useStore();
  const [name, setName] = useState(settings.my_name);
  const ask = () =>
    run(async () => {
      const path = await api.chooseTeacherTarget(name.trim());
      if (path === null) return;
      await api.permitAsk(name, path);
      onDone();
    });
  return (
    <Form title={t("wizard.join")} action={t("wizard.ask_save")} disabled={name.trim() === ""} onSubmit={ask} onBack={onBack}>
      <TextField label={t("wizard.my_name")} value={name} onChange={setName} maxLength={60} autoFocus />
      <p className="text-muted">{t("wizard.ask_help")}</p>
    </Form>
  );
}

function JoinForm({ onDone, onBack }: { onDone: () => void; onBack: () => void }) {
  const { status, run } = useStore();
  const join = async () => {
    let joined = false;
    const ok = await run(async () => {
      const path = await api.choosePermitFile();
      if (path === null) return;
      await api.permitJoin(path);
      joined = true;
    });
    if (ok && joined) onDone();
  };
  return (
    <Form title={t("wizard.join")} action={t("wizard.join_load")} disabled={false} onSubmit={join} onBack={onBack}>
      <p>{t("wizard.join_help")}</p>
      <p>
        {t("wizard.key_code")} <strong className="font-mono text-base select-text">{status?.key_code}</strong>
      </p>
    </Form>
  );
}

function BackupStep({ onDone }: { onDone: () => void }) {
  const [saved, setSaved] = useState(false);
  return (
    <Sheet title={t("wizard.backup_title")}>
      <Note role="note" className="mb-5">
        {t("wizard.backup_warning")}
      </Note>
      <div className="flex items-center gap-3">
        <BackupButton onSaved={() => setSaved(true)} />
        {saved && <span className="text-ok">{t("wizard.backup_done")}</span>}
      </div>
      <div className="mt-7 flex">
        <Button disabled={!saved} onClick={onDone}>
          {t("common.next")}
        </Button>
      </div>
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
    <Form title={t("wizard.room_title")} action={t("common.next")} disabled={name.trim() === ""} onSubmit={create}>
      <TextField label={t("rooms.name")} value={name} onChange={setName} maxLength={40} autoFocus />
    </Form>
  );
}

function Choice({ icon, title, help, onClick }: { icon: IconName; title: string; help: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex w-full items-center gap-5 border-t border-line px-2 py-5 text-left hover:bg-ground"
    >
      <Icon name={icon} className="size-8" />
      <span className="min-w-0 flex-1">
        <span className="block text-xl font-extrabold">{title}</span>
        <span className="mt-0.5 block text-muted">{help}</span>
      </span>
      <Icon name="right" />
    </button>
  );
}

/** First start: the organization, its backup and the first room. */
export function Wizard({ onDone }: { onDone: () => void }) {
  // The request was written at an earlier start: now the answer is awaited.
  const [step, setStep] = useState<Step>(() => (useStore.getState().status?.joining ? "join" : "choose"));
  const [room, setRoom] = useState<{ id: string; name: string }>();
  const [former, setFormer] = useState("");
  const back = () => setStep("choose");
  // An error stays until it is closed, but the one of a finished step is not true any more.
  useEffect(() => () => useStore.setState({ notice: null, failure: null }), [step]);
  return (
    <main className="flex h-full">
      <div aria-hidden className="w-2/5 shrink-0 overflow-hidden max-lg:w-1/4">
        <Screens tone="blue" />
      </div>
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-16 py-10 max-lg:px-8">
        <p className="mb-14 flex items-center gap-2.5 text-xl font-extrabold max-lg:mb-8">
          <Mark /> Linor
        </p>
        {step === "choose" && (
          <section className="max-w-xl">
            <h1 className="font-tall text-6xl leading-[0.95] font-extrabold">{t("wizard.title")}</h1>
            <p className="mt-3 mb-7 text-lg text-muted">{t("wizard.who")}</p>
            <div className="border-b border-line">
              <Choice icon="person" title={t("wizard.teacher")} help={t("wizard.teacher_help")} onClick={() => setStep("ask")} />
              <Choice icon="admin" title={t("wizard.admin")} help={t("wizard.admin_help")} onClick={() => setStep("create")} />
              <Choice icon="restore" title={t("wizard.backup")} help={t("wizard.backup_help")} onClick={() => setStep("restore")} />
            </div>
          </section>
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
        {step === "ask" && <AskForm onDone={() => setStep("join")} onBack={back} />}
        {step === "join" && <JoinForm onDone={onDone} onBack={() => setStep("ask")} />}
        {step === "backup" && <BackupStep onDone={() => setStep("room")} />}
        {step === "room" && (
          <RoomStep
            onDone={(created) => {
              setRoom(created);
              setStep("package");
            }}
          />
        )}
        {step === "package" && room && (
          <Sheet title={t("wizard.package_title")}>
            <RoomPackage roomId={room.id} name={room.name} />
            <div className="mt-7 flex">
              <Button onClick={onDone}>{t("wizard.finish")}</Button>
            </div>
          </Sheet>
        )}
      </div>
    </main>
  );
}
