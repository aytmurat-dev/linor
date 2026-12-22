import { Button, Card, t, TextField } from "@linor/ui-kit";
import { useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { BackupButton } from "../components/BackupButton";
import { RoomPackage } from "../components/RoomPackage";
import { useStore } from "../store";

const MIN_PASSWORD = 8;

type Step = "choose" | "create" | "restore" | "backup" | "room" | "package";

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
    <Card title={title}>
      <form onSubmit={(e) => void submit(e)}>
        <div className="space-y-3">{children}</div>
        <div className="mt-5 flex justify-end gap-2">
          {onBack && (
            <Button kind="secondary" onClick={onBack}>
              {t("common.back")}
            </Button>
          )}
          <Button type="submit" disabled={disabled || working}>
            {working ? t("common.wait") : action}
          </Button>
        </div>
      </form>
    </Card>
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

function RestoreForm({ onDone, onBack }: { onDone: () => void; onBack: () => void }) {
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
    if (await run(() => api.orgRestore(path, password, name))) onDone();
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

function BackupStep({ onDone }: { onDone: () => void }) {
  const [saved, setSaved] = useState(false);
  return (
    <Card title={t("wizard.backup_title")}>
      <p className="mb-4 rounded-md bg-warn/10 p-3">{t("wizard.backup_warning")}</p>
      <div className="flex items-center gap-3">
        <BackupButton onSaved={() => setSaved(true)} />
        {saved && <span className="text-ok">{t("wizard.backup_done")}</span>}
      </div>
      <div className="mt-5 flex justify-end">
        <Button disabled={!saved} onClick={onDone}>
          {t("common.next")}
        </Button>
      </div>
    </Card>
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

function Choice({ title, help, onClick }: { title: string; help: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="w-full rounded-lg border border-line bg-white p-4 text-left hover:border-accent"
    >
      <span className="block text-base font-semibold">{title}</span>
      <span className="mt-1 block text-muted">{help}</span>
    </button>
  );
}

/** First start: the organization, its backup and the first room. */
export function Wizard({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState<Step>("choose");
  const [room, setRoom] = useState<{ id: string; name: string }>();
  const back = () => setStep("choose");
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto max-w-xl px-6 py-12">
        <h1 className="mb-6 text-2xl font-semibold">{t("wizard.title")}</h1>
        {step === "choose" && (
          <div className="space-y-3">
            <Choice title={t("wizard.create")} help={t("wizard.create_help")} onClick={() => setStep("create")} />
            <Choice title={t("wizard.restore")} help={t("wizard.restore_help")} onClick={() => setStep("restore")} />
          </div>
        )}
        {step === "create" && <CreateForm onDone={() => setStep("backup")} onBack={back} />}
        {step === "restore" && <RestoreForm onDone={onDone} onBack={back} />}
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
          <Card title={t("wizard.package_title")}>
            <RoomPackage roomId={room.id} name={room.name} />
            <div className="mt-5 flex justify-end">
              <Button onClick={onDone}>{t("wizard.finish")}</Button>
            </div>
          </Card>
        )}
      </div>
    </div>
  );
}
