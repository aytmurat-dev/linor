import { Button, errorText, Icon, Modal, Note, SelectField, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState, type ReactNode, type SyntheticEvent } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { TD, TH } from "./table";

export const mb = (size: number) => t("install.size", { mb: Math.max(1, Math.round(size / 1_048_576)) });
export const titleOf = (item: { name: string; version: string }) => [item.name, item.version].filter(Boolean).join(" ");

/** The computers of one room or of all, as small cards with a field. */
function PcPicker({ pcs, type, chosen, note, onChange }: {
  pcs: api.SoftPc[];
  type: "checkbox" | "radio";
  chosen: string[];
  /** What is said about a computer under its name. */
  note: (pc: api.SoftPc) => string;
  onChange: (chosen: string[]) => void;
}) {
  return (
    <ul className="grid max-h-64 grid-cols-[repeat(auto-fill,minmax(7.5rem,1fr))] gap-1.5 overflow-y-auto p-1">
      {pcs.map((pc) => {
        const on = chosen.includes(pc.agent_pk);
        const about = note(pc);
        return (
          <li key={pc.agent_pk}>
            <label className="flex h-full min-h-11 items-center gap-2 rounded-md bg-ground px-2.5 py-1.5 font-semibold">
              <input
                type={type}
                name="soft-pc"
                className="shrink-0"
                checked={on}
                onChange={() =>
                  onChange(type === "radio" ? [pc.agent_pk] : on ? chosen.filter((pk) => pk !== pc.agent_pk) : [...chosen, pc.agent_pk])
                }
              />
              <span className="min-w-0 leading-tight break-words">
                {pc.pc_name}
                {about !== "" && <span className="block text-xs font-normal text-muted">{about}</span>}
              </span>
            </label>
          </li>
        );
      })}
    </ul>
  );
}

/** The computers of the chosen room; the choice is there only when it is one. */
function useRoomFilter(pcs: api.SoftPc[]) {
  const rooms = useStore((s) => s.rooms);
  const [room, setRoom] = useState("");
  const field = rooms.length > 1 && (
    <SelectField
      className="mb-3"
      label={t("policy.room")}
      value={room}
      onChange={setRoom}
      options={[{ value: "", text: t("soft.all_rooms") }, ...rooms.map((r) => ({ value: r.room_id, text: r.name }))]}
    />
  );
  return { field, shown: pcs.filter((pc) => room === "" || pc.room_id === room) };
}

/** Which computers get the program. */
export function InstallModal({ item, pcs, has, first, onRun, onClose }: {
  item: api.Item;
  pcs: api.SoftPc[];
  /** Computers that have it, also an older version. */
  has: string[];
  /** Chosen from the beginning; else those that do not have it. */
  first?: string[];
  onRun: (targets: string[]) => void;
  onClose: () => void;
}) {
  const without = (list: api.SoftPc[]) => list.filter((pc) => !has.includes(pc.agent_pk)).map((pc) => pc.agent_pk);
  const [chosen, setChosen] = useState(() => first ?? without(pcs));
  const { field, shown } = useRoomFilter(pcs);
  const targets = shown.map((pc) => pc.agent_pk).filter((pk) => chosen.includes(pk));
  return (
    <ConfirmModal
      title={t("soft.install_title", { name: titleOf(item) })}
      action={t("soft.install_to", { count: targets.length })}
      disabled={targets.length === 0}
      onConfirm={() => onRun(targets)}
      onClose={onClose}
    >
      {field}
      <div className="mb-2 flex flex-wrap items-center gap-2">
        <Button small kind="secondary" onClick={() => setChosen(shown.map((pc) => pc.agent_pk))}>
          {t("soft.pick_all")}
        </Button>
        <Button small kind="secondary" onClick={() => setChosen(without(shown))}>
          {t("soft.pick_missing")}
        </Button>
        <span role="status" className="ml-auto font-semibold">
          {t("soft.picked", { count: targets.length })}
        </span>
      </div>
      <PcPicker
        pcs={shown}
        type="checkbox"
        chosen={targets}
        note={(pc) =>
          [has.includes(pc.agent_pk) && t("soft.pc_has"), !pc.online && t("soft.pc_off")].filter(Boolean).join(", ")
        }
        onChange={setChosen}
      />
      <p className="mt-2.5 text-sm text-muted">{t("soft.off_help")}</p>
    </ConfirmModal>
  );
}

/** An installer that nobody has tried goes to one computer first (10.5). */
export function TryModal({ item, pcs, onRun, onClose }: {
  item: api.Item;
  pcs: api.SoftPc[];
  onRun: (targets: string[]) => void;
  onClose: () => void;
}) {
  const { field, shown } = useRoomFilter(pcs.filter((pc) => pc.online));
  const [chosen, setChosen] = useState<string[]>([]);
  const target = shown.find((pc) => chosen.includes(pc.agent_pk));
  return (
    <ConfirmModal
      title={t("soft.try_title", { name: titleOf(item) })}
      action={target ? t("soft.try_on", { name: target.pc_name }) : t("soft.try")}
      icon="run"
      disabled={!target}
      onConfirm={() => target && onRun([target.agent_pk])}
      onClose={onClose}
    >
      <p className="mb-3">{t("soft.try_text")}</p>
      {field}
      {shown.length === 0 ? (
        <Note>{t("soft.none_online")}</Note>
      ) : (
        <PcPicker pcs={shown} type="radio" chosen={chosen} note={() => ""} onChange={setChosen} />
      )}
      {item.signer === null && (
        <Note className="mt-3">
          <strong>{t("soft.unsigned_file")}</strong> <span className="font-normal">{t("soft.unsigned_text")}</span>
        </Note>
      )}
    </ConfirmModal>
  );
}

export function RemoveModal({ name, count, onRun, onClose }: {
  name: string;
  count: number;
  onRun: () => void;
  onClose: () => void;
}) {
  return (
    <ConfirmModal
      danger
      title={t("soft.remove_title", { name, count })}
      action={t("soft.remove_from", { count })}
      onConfirm={onRun}
      onClose={onClose}
    >
      <p>{t("soft.remove_text")}</p>
    </ConfirmModal>
  );
}

/** How an installer, or what removes a program, works without a window. */
export function ArgsModal({ title, text, first = "", action, onSave, onClose }: {
  title: string;
  text: string;
  first?: string;
  action: string;
  onSave: (args: string) => void;
  onClose: () => void;
}) {
  const [args, setArgs] = useState(first);
  const ready = args.trim() !== "";
  const save = () => ready && onSave(args.trim());
  return (
    <ConfirmModal title={title} action={action} disabled={!ready} onConfirm={save} onClose={onClose}>
      <p className="mb-3">{text}</p>
      <form
        onSubmit={(e: SyntheticEvent) => {
          e.preventDefault();
          save();
        }}
      >
        <TextField label={t("soft.args")} value={args} placeholder="/S" maxLength={500} autoFocus onChange={setArgs} />
      </form>
      <p className="mt-2.5 text-sm text-muted">{t("soft.args_help")}</p>
    </ConfirmModal>
  );
}

/** Looks for a program on the internet; `pick`: what a click on a found one does. */
export function SearchModal({ title, first = "", action, note, onPick, onFile, onClose }: {
  title: string;
  first?: string;
  action: string;
  note: string;
  onPick: (found: api.Found) => void;
  onFile?: () => void;
  onClose: () => void;
}) {
  const [query, setQuery] = useState(first);
  const [found, setFound] = useState<api.Found[]>();
  const [error, setError] = useState<string>();
  const [working, setWorking] = useState(false);
  const [winget, setWinget] = useState<boolean>();
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    api.softWinget().then(
      (version) => setWinget(version !== null),
      () => setWinget(true),
    );
    return () => void (open.current = false);
  }, []);
  const search = useCallback(async () => {
    if (query.trim() === "") return;
    setWorking(true);
    setError(undefined);
    try {
      const list = await api.softSearch(query.trim());
      if (open.current) setFound(list);
    } catch (e) {
      const { code, params } = api.toAppError(e);
      if (code === "soft_no_winget") setWinget(false);
      else setError(errorText(code, params));
      setFound(undefined);
    }
    setWorking(false);
  }, [query]);

  let body: ReactNode;
  if (winget === false)
    body = (
      <div>
        <h3 className="font-extrabold">{t("soft.no_winget_title")}</h3>
        <p className="mt-1.5">{t("soft.no_winget_text")}</p>
        {onFile && (
          <Button small kind="secondary" icon="file" className="mt-3" onClick={onFile}>
            {t("soft.add_file")}
          </Button>
        )}
      </div>
    );
  else
    body = (
      <>
        <form
          className="flex items-end gap-2"
          onSubmit={(e: SyntheticEvent) => {
            e.preventDefault();
            void search();
          }}
        >
          <TextField
            className="min-w-0 flex-1"
            label={t("soft.search_name")}
            value={query}
            maxLength={100}
            autoFocus
            onChange={setQuery}
          />
          <Button type="submit" kind="secondary" icon="search" disabled={working || query.trim() === ""}>
            {t("soft.search_do")}
          </Button>
        </form>
        <div role="status" aria-live="polite" className="mt-3">
          {working && <p>{t("soft.searching")}</p>}
          {!working && found?.length === 0 && <p>{t("soft.nothing_found")}</p>}
        </div>
        {error !== undefined && (
          <Note
            role="alert"
            action={
              <Button small kind="secondary" icon="refresh" onClick={() => void search()}>
                {t("common.retry")}
              </Button>
            }
          >
            {error}
          </Note>
        )}
        {!working && found !== undefined && found.length > 0 && (
          <table className="w-full">
            <thead>
              <tr>
                <th className={TH}>{t("soft.program")}</th>
                <th className={TH}>{t("soft.version")}</th>
                <th className={TH} />
              </tr>
            </thead>
            <tbody>
              {found.map((f) => (
                <tr key={f.winget_id}>
                  <td className={TD}>
                    <strong className="block break-words">{f.name}</strong>
                    <span className="text-sm break-all text-muted">{f.winget_id}</span>
                  </td>
                  <td className={TD}>{f.version}</td>
                  <td className={`${TD} text-right`}>
                    <Button small kind="secondary" aria-label={`${action}: ${f.name}`} onClick={() => onPick(f)}>
                      {action}
                    </Button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <p className="mt-3 text-sm text-muted">{note}</p>
      </>
    );
  return (
    <Modal
      title={title}
      onClose={onClose}
      footer={
        <Button kind="secondary" onClick={onClose}>
          {t("common.close")}
        </Button>
      }
    >
      {body}
    </Modal>
  );
}

/** Nobody knows how far it is. */
export const Working = ({ text }: { text: string }) => (
  <span className="inline-flex items-center gap-2 font-semibold text-link">
    <Icon name="collect" className="size-4.5 animate-pulse" />
    {text}
  </span>
);
