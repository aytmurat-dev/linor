import { Button, errorText, IconButton, Note, SelectField, t, Tag, TextField, type TextKey } from "@linor/ui-kit";
import { Fragment, useCallback, useEffect, useState, type ReactNode } from "react";
import * as api from "../api";
import { Banner } from "../components/Banner";
import { ConfirmModal } from "../components/ConfirmModal";
import { InstallAsks } from "../components/InstallAsks";
import { Empty, PageHead } from "../components/PageHead";
import { ArgsModal, InstallModal, mb, RemoveModal, SearchModal, titleOf, TryModal, Working } from "../components/SoftModals";
import { TD, TH } from "../components/table";
import { LoadError, useLoad } from "../load";
import { useStore } from "../store";
import { whenText } from "../text";

const REFRESH_MS = 1_000;
/** The backend asks only the computers where something has changed. */
const PROGRAMS_MS = 5_000;
const INSTALLER = /\.(msi|exe)$/i;

type Tab = "store" | "here" | "orders";
type Dialog =
  | { kind: "search" }
  | { kind: "link"; program: api.Program }
  | { kind: "args"; item: api.Item }
  | { kind: "try"; item: api.Item }
  | { kind: "install"; item: api.Item; first?: string[] }
  | { kind: "forget"; item: api.Item }
  | { kind: "remove"; program: api.Program; args?: string }
  | { kind: "remove_args"; program: api.Program };

const OPEN: api.RowState[] = ["waiting", "sending", "queued", "running"];
const isOpen = (row: api.Row) => OPEN.includes(row.state);
const isDone = (row: api.Row) => row.state === "done" || row.state === "reboot";
const isBad = (row: api.Row) => row.state === "failed" || row.state === "expired";

/** The rows of one order stand together; the newest order is the first. */
function ordersOf(rows: api.Row[]): api.Row[][] {
  const orders = new Map<string, api.Row[]>();
  for (const row of rows) orders.set(row.order_id, [...(orders.get(row.order_id) ?? []), row]);
  return [...orders.values()];
}

/** Only programs for all users are removed by the system. */
const removable = (program: api.Program) => program.on.filter((pc) => pc.scope === "machine");
const pksOf = (on: api.OnPc[]) => [...new Set(on.map((pc) => pc.agent_pk))];

/** Why it did not work, in words. */
export function failText(row: Pick<api.Row, "code" | "exit">): string {
  const { code, exit } = row;
  if (code === "exit") return t("soft.fail_exit", { code: exit ?? "?" });
  const key = `soft.fail_${code}` as TextKey;
  const text = t(key);
  return text === key ? errorText(code ?? "") : text;
}

function rowText(row: api.Row, online: boolean): string {
  switch (row.state) {
    case "waiting":
      if (!online) return t(row.action === "install" ? "soft.row_off" : "soft.row_off_remove");
      return row.code === null ? t("soft.row_waiting") : errorText(row.code);
    case "sending":
      return t("update.state_sending", { percent: row.percent });
    case "running":
      return t(row.action === "install" ? "soft.row_installing" : "soft.row_removing");
    case "failed":
      return failText(row);
    default:
      return t(`soft.row_${row.state}`);
  }
}

const TILES: Partial<Record<api.RowState, string>> = {
  done: "bg-ok-soft text-ok",
  reboot: "bg-sun-soft text-warn",
  sending: "bg-link-soft text-link",
  running: "bg-link-soft text-link",
  failed: "bg-danger-soft text-danger-strong",
  expired: "bg-danger-soft text-danger-strong",
};

/** Programs that are installed, updated and removed on many computers at once (10.7). */
export function SoftTab({ onBackup }: { onBackup: () => void }) {
  const { run, notify, rooms } = useStore();
  const [state, setState] = useState<api.SoftState>();
  const [list, setList] = useState<api.Programs>();
  const [tab, setTab] = useState<Tab>("store");
  const [dialog, setDialog] = useState<Dialog>();
  const [working, setWorking] = useState(false);

  const { load, failed } = useLoad(useCallback(async () => setState(await api.softState()), []));
  const { load: loadList, failed: listFailed } = useLoad(useCallback(async () => setList(await api.softPrograms(false)), []));
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), REFRESH_MS);
    return () => clearInterval(timer);
  }, [load]);
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    let active = true;
    // The first answer takes some seconds: the next question waits for it.
    const next = async () => {
      await loadList();
      if (active) timer = setTimeout(() => void next(), PROGRAMS_MS);
    };
    void next();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [loadList]);

  const act = useCallback(
    async (action: () => Promise<void>) => {
      setWorking(true);
      const done = await run(action);
      await load();
      setWorking(false);
      return done;
    },
    [run, load],
  );
  const may = state?.owner === true && state.recovery;
  const add = useCallback(
    (paths: string[]) =>
      act(async () => {
        for (const path of paths) await api.softAddFile(path);
        notify(t("soft.added"));
        setTab("store");
      }),
    [act, notify],
  );
  useEffect(() => {
    const stop = api.onFilesDropped((paths) => {
      const files = paths.filter((path) => INSTALLER.test(path));
      if (may && files.length > 0) void add(files);
    });
    return () => void stop.then((f) => f());
  }, [may, add]);
  const choose = () => {
    setDialog(undefined);
    void run(async () => {
      const path = await api.chooseInstaller();
      if (path !== null) await add([path]);
    });
  };

  const problem = <LoadError text={failed ?? listFailed} onRetry={() => void Promise.all([load(), loadList()])} />;
  if (state === undefined) return problem;
  const pcs = list?.pcs ?? [];
  const nameOf = (pk: string) => {
    const pc = pcs.find((p) => p.agent_pk === pk);
    if (pc === undefined) return "–";
    // Two rooms may have the same names.
    const twice = pcs.some((p) => p !== pc && p.pc_name === pc.pc_name);
    const room = twice && rooms.find((r) => r.room_id === pc.room_id)?.name;
    return room ? `${pc.pc_name} (${room})` : pc.pc_name;
  };
  const programOf = (item: api.Item) => list?.programs.find((p) => p.item_id === item.item_id);

  /** Asks what is still missing before the program can go to `first`. */
  const install = (item: api.Item, first?: string[]) =>
    setDialog(
      item.args === null ? { kind: "args", item } : item.tested ? { kind: "install", item, first } : { kind: "try", item },
    );
  const order = (wanted: api.Wanted, targets: string[]) => {
    setDialog(undefined);
    void act(async () => {
      await api.softRun(wanted, targets);
      setTab("orders");
    });
  };
  const update = (program: api.Program, first: string[]) => {
    const item = state.items.find((i) => i.item_id === program.item_id);
    const id = program.winget_id;
    if (item && (item.version === program.latest || id === null)) return install(item, first);
    if (id === null) return;
    setTab("store");
    void act(async () => {
      await api.softFetch(id, program.name);
      const { items } = await api.softState();
      const [fresh] = items.filter((i) => i.winget_id === id).sort((a, b) => b.added_ms - a.added_ms);
      if (fresh) install(fresh, first);
    });
  };
  const remove = (program: api.Program, args?: string) =>
    order({ action: "remove", name: program.name, publisher: program.publisher, args }, pksOf(removable(program)));

  const orders = ordersOf(state.rows);
  const running = orders.find((rows) => rows.some(isOpen));
  const tabs: [Tab, string][] = [
    ["store", t("soft.tab_store")],
    ["here", t("soft.tab_here")],
    [
      "orders",
      running ? t("soft.tab_orders_now", { done: running.filter(isDone).length, total: running.length }) : t("soft.tab_orders"),
    ],
  ];
  const nothing = state.items.length === 0 && state.fetches.length === 0;
  const adding = (kind: "primary" | "secondary") => (
    <>
      <Button kind={kind} icon="search" disabled={!may || working} onClick={() => setDialog({ kind: "search" })}>
        {t("soft.search")}
      </Button>
      <Button kind="secondary" icon="file" disabled={!may || working} onClick={choose}>
        {t("soft.add_file")}
      </Button>
    </>
  );
  const shared = { state, may, working, pcs, nameOf, setDialog };
  return (
    <>
      <PageHead title={t("admin.tab_soft")} help={t("soft.help")}>
        <div className="flex flex-wrap gap-2">{adding("secondary")}</div>
      </PageHead>
      {problem}
      {!state.owner && (
        <Note tone="grey" icon="key" role="note" className="mb-6">
          {t("soft.deputy")}
        </Note>
      )}
      {state.owner && !state.recovery && (
        <Banner tone="bg-sun" title={t("soft.need_key_title")} text={t("soft.need_key_text")}>
          <Button icon="key" onClick={onBackup}>
            {t("org_key.create")}
          </Button>
        </Banner>
      )}
      {state.owner && <InstallAsks />}
      <div role="tablist" aria-label={t("admin.tab_soft")} className="mb-5 flex flex-wrap gap-1">
        {tabs.map(([name, text]) => (
          <button
            key={name}
            type="button"
            role="tab"
            aria-selected={tab === name}
            onClick={() => setTab(name)}
            className="min-h-10 rounded-md bg-ground px-3.5 font-bold transition-colors hover:bg-sunk aria-selected:bg-accent aria-selected:text-white"
          >
            {text}
          </button>
        ))}
      </div>
      {tab === "store" &&
        (nothing ? (
          <Empty icon="collect" title={t("soft.empty_title")} text={t("soft.empty_text")}>
            {may && adding("primary")}
          </Empty>
        ) : (
          <Store
            {...shared}
            ready={list !== undefined}
            onInstall={install}
            onRetry={(fetch) => void act(() => api.softFetch(fetch.winget_id, fetch.name))}
          />
        ))}
      {tab === "here" && (
        <Here
          {...shared}
          list={list}
          onInstall={install}
          onUpdate={update}
          onCheck={() => void act(api.softCheckLatest)}
          onRefresh={() =>
            void act(async () => {
              setList(await api.softPrograms(true));
            })
          }
        />
      )}
      {tab === "orders" && (
        <Orders
          {...shared}
          orders={orders}
          onCancel={(rows, pk) => void act(() => api.softCancel(rows[0]!.order_id, pk))}
          onAgain={(rows) => {
            const [{ action, item_id, name }] = rows as [api.Row];
            const targets = rows.map((row) => row.agent_pk);
            const publisher = list?.programs.find((p) => p.name === name)?.publisher;
            if (action === "install" && item_id !== null) order({ action, item_id }, targets);
            else if (publisher !== undefined) order({ action: "remove", name, publisher }, targets);
          }}
          canRepeat={([row]) =>
            row?.action === "install"
              ? state.items.some((i) => i.item_id === row.item_id)
              : list?.programs.some((p) => p.name === row?.name) === true
          }
        />
      )}

      {dialog?.kind === "search" && (
        <SearchModal
          title={t("soft.search")}
          action={t("soft.add")}
          note={t("soft.search_note")}
          onFile={choose}
          onPick={(found) => {
            setDialog(undefined);
            setTab("store");
            void act(() => api.softFetch(found.winget_id, found.name));
          }}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "link" && (
        <SearchModal
          title={t("soft.link_title", { name: dialog.program.name })}
          first={dialog.program.name}
          action={t("soft.link_do")}
          note={t("soft.link_note")}
          onPick={(found) => {
            const { name, publisher } = dialog.program;
            setDialog(undefined);
            void act(async () => {
              await api.softLink(name, publisher, found.winget_id);
              await loadList();
            });
          }}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "args" && (
        <ArgsModal
          title={t("soft.args_title", { name: dialog.item.name })}
          text={t("soft.args_text")}
          first={dialog.item.args ?? ""}
          action={t("common.save")}
          onSave={(args) => {
            const { item_id, name, version } = dialog.item;
            setDialog(undefined);
            void act(() => api.softSetItem(item_id, name, version, args));
          }}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "try" && (
        <TryModal
          item={dialog.item}
          pcs={pcs}
          onRun={(targets) => order({ action: "install", item_id: dialog.item.item_id }, targets)}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "install" && (
        <InstallModal
          item={dialog.item}
          pcs={pcs}
          has={pksOf(programOf(dialog.item)?.on ?? [])}
          first={dialog.first}
          onRun={(targets) => order({ action: "install", item_id: dialog.item.item_id }, targets)}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "forget" && (
        <RemoveItem
          item={dialog.item}
          onRun={() => {
            setDialog(undefined);
            void act(() => api.softForget(dialog.item.item_id));
          }}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "remove" && (
        <RemoveModal
          name={dialog.program.name}
          count={pksOf(removable(dialog.program)).length}
          onRun={() => remove(dialog.program, dialog.args)}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "remove_args" && (
        <ArgsModal
          title={t("soft.remove_args_title", { name: dialog.program.name })}
          text={t("soft.remove_args_text")}
          action={t("common.next")}
          onSave={(args) => setDialog({ kind: "remove", program: dialog.program, args })}
          onClose={() => setDialog(undefined)}
        />
      )}
    </>
  );
}

function RemoveItem({ item, onRun, onClose }: { item: api.Item; onRun: () => void; onClose: () => void }) {
  return (
    <ConfirmModal title={t("soft.forget_title", { name: titleOf(item) })} action={t("soft.forget")} danger onConfirm={onRun} onClose={onClose}>
      <p>{t("soft.forget_text")}</p>
    </ConfirmModal>
  );
}

interface Shared {
  state: api.SoftState;
  /** The key of the organization is here and a recovery key exists. */
  may: boolean;
  working: boolean;
  pcs: api.SoftPc[];
  nameOf: (pk: string) => string;
  setDialog: (dialog: Dialog) => void;
}

function Store({ state, may, working, ready, nameOf, setDialog, onInstall, onRetry }: Shared & {
  /** The computers are known. */
  ready: boolean;
  onInstall: (item: api.Item) => void;
  onRetry: (fetch: api.Fetch) => void;
}) {
  const triedOn = (item: api.Item) => state.rows.findLast((row) => row.item_id === item.item_id && isDone(row))?.agent_pk;
  return (
    <>
      <table className="w-full">
        <thead>
          <tr>
            <th className={`${TH} pl-3`}>{t("soft.program")}</th>
            <th className={TH}>{t("soft.version")}</th>
            <th className={TH}>{t("soft.signature")}</th>
            <th className={TH}>{t("pcs.state")}</th>
            <th className={TH} />
          </tr>
        </thead>
        <tbody>
          {state.fetches.map((fetch) => (
            <tr key={fetch.winget_id}>
              <td className={`${TD} pl-3 font-bold`}>{fetch.name}</td>
              <td colSpan={3} className={TD}>
                {fetch.code === null ? (
                  <Working text={t("soft.fetching")} />
                ) : (
                  <span className="font-semibold text-danger">{errorText(fetch.code)}</span>
                )}
              </td>
              <td className={`${TD} text-right`}>
                {fetch.code !== null && (
                  <Button small kind="secondary" icon="refresh" disabled={!may || working} onClick={() => onRetry(fetch)}>
                    {t("common.retry")}
                  </Button>
                )}
              </td>
            </tr>
          ))}
          {state.items.map((item) => {
            const tried = triedOn(item);
            const label = titleOf(item);
            return (
              <tr key={item.item_id}>
                <td className={`${TD} pl-3`}>
                  <strong className="block break-words">{item.name}</strong>
                  <span className="text-sm text-muted">{`${mb(item.size)}, ${item.ext}`}</span>
                </td>
                <td className={TD}>{item.version || "–"}</td>
                <td className={TD}>
                  <Tag tone={item.signer === null ? "yellow" : "green"}>{item.signer ?? t("soft.unsigned")}</Tag>
                </td>
                <td className={TD}>
                  {item.args === null ? (
                    <Tag tone="red">{t("soft.no_args")}</Tag>
                  ) : item.tested ? (
                    <Tag tone="green">
                      {tried !== undefined && nameOf(tried) !== "–" ? t("soft.tested_on", { name: nameOf(tried) }) : t("soft.tested")}
                    </Tag>
                  ) : (
                    <Tag tone="yellow">{t("soft.not_tested")}</Tag>
                  )}
                </td>
                <td className={`${TD} text-right whitespace-nowrap`}>
                  <Button
                    small
                    kind={item.tested && item.args !== null ? "primary" : "secondary"}
                    icon={item.args === null ? "edit" : item.tested ? undefined : "run"}
                    disabled={!may || working || !ready}
                    aria-label={`${t(item.args === null ? "soft.write_args" : item.tested ? "soft.install" : "soft.try")}: ${label}`}
                    onClick={() => onInstall(item)}
                  >
                    {t(item.args === null ? "soft.write_args" : item.tested ? "soft.install" : "soft.try")}
                  </Button>
                  {item.kind === "unknown" && item.args !== null && (
                    <IconButton
                      icon="edit"
                      label={`${t("soft.args")}: ${label}`}
                      disabled={!may || working}
                      onClick={() => setDialog({ kind: "args", item })}
                    />
                  )}
                  <IconButton
                    icon="trash"
                    label={`${t("soft.forget")}: ${label}`}
                    disabled={!may || working}
                    onClick={() => setDialog({ kind: "forget", item })}
                  />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {may && <p className="mt-4 text-muted">{t("soft.drop")}</p>}
    </>
  );
}

function Here({ state, list, may, working, pcs, nameOf, setDialog, onInstall, onUpdate, onCheck, onRefresh }: Shared & {
  list: api.Programs | undefined;
  onInstall: (item: api.Item, first: string[]) => void;
  onUpdate: (program: api.Program, first: string[]) => void;
  onCheck: () => void;
  onRefresh: () => void;
}) {
  const rooms = useStore((s) => s.rooms);
  const [text, setText] = useState("");
  const [room, setRoom] = useState("");
  const [show, setShow] = useState("all");
  const [opened, setOpened] = useState<string>();
  if (list === undefined) return <Working text={t("soft.reading")} />;
  const own = pcs.filter((pc) => room === "" || pc.room_id === room);
  const known = own.filter((pc) => pc.known);
  const unknown = own.filter((pc) => !pc.known);
  const inRoom = new Set(known.map((pc) => pc.agent_pk));
  const query = text.trim().toLowerCase();
  const rows = list.programs
    .map((program) => {
      const on = program.on.filter((pc) => inRoom.has(pc.agent_pk));
      const has = pksOf(on);
      return {
        program: { ...program, on },
        has,
        old: pksOf(on.filter((pc) => pc.old === true)),
        missing: known.map((pc) => pc.agent_pk).filter((pk) => !has.includes(pk)),
      };
    })
    .filter(
      ({ program, has, old, missing }) =>
        has.length > 0 &&
        `${program.name} ${program.publisher}`.toLowerCase().includes(query) &&
        (show !== "old" || old.length > 0) &&
        (show !== "missing" || missing.length > 0),
    );

  const buttons = ({ program, old, missing }: (typeof rows)[number]): ReactNode => {
    if (program.protected) return <Tag>{t("soft.protected")}</Tag>;
    const item = state.items.find((i) => i.item_id === program.item_id);
    const off = !may || working;
    const system = removable(program);
    return (
      <span className="inline-flex flex-wrap items-center justify-end gap-1">
        {old.length > 0 && (item !== undefined || program.winget_id !== null) ? (
          <Button small kind="secondary" disabled={off} aria-label={`${t("soft.update")}: ${program.name}`} onClick={() => onUpdate(program, old)}>
            {t("soft.update")}
          </Button>
        ) : (
          item !== undefined &&
          missing.length > 0 && (
            <Button small kind="secondary" disabled={off} aria-label={`${t("soft.to_missing")}: ${program.name}`} onClick={() => onInstall(item, missing)}>
              {t("soft.to_missing")}
            </Button>
          )
        )}
        {system.length === 0 ? (
          <Tag>{t("soft.own_only")}</Tag>
        ) : system.every((pc) => pc.removal === "manual") ? (
          <>
            <Tag>{t("soft.manual")}</Tag>
            <IconButton
              icon="edit"
              label={`${t("soft.write_args")}: ${program.name}`}
              disabled={off}
              onClick={() => setDialog({ kind: "remove_args", program })}
            />
          </>
        ) : (
          <Button small kind="bare" icon="trash" disabled={off} aria-label={`${t("soft.remove")}: ${program.name}`} onClick={() => setDialog({ kind: "remove", program })}>
            {t("soft.remove")}
          </Button>
        )}
      </span>
    );
  };
  return (
    <>
      <div className="mb-4 flex flex-wrap items-end gap-2">
        <TextField className="w-56" label={t("soft.find")} type="search" value={text} placeholder={t("soft.search_name")} onChange={setText} />
        {rooms.length > 1 && (
          <SelectField
            className="w-48"
            label={t("policy.room")}
            value={room}
            onChange={setRoom}
            options={[{ value: "", text: t("soft.all_rooms") }, ...rooms.map((r) => ({ value: r.room_id, text: r.name }))]}
          />
        )}
        <SelectField
          className="w-48"
          label={t("soft.show")}
          value={show}
          onChange={setShow}
          options={[
            { value: "all", text: t("soft.show_all") },
            { value: "old", text: t("soft.show_old") },
            { value: "missing", text: t("soft.show_missing") },
          ]}
        />
        {state.checking ? (
          <span className="flex min-h-11 items-center px-3">
            <Working text={t("soft.checking")} />
          </span>
        ) : (
          <Button kind="bare" icon="refresh" disabled={!state.owner || working} onClick={onCheck}>
            {t("soft.check")}
          </Button>
        )}
        <Button kind="bare" disabled={working} onClick={onRefresh}>
          {t("soft.reread")}
        </Button>
      </div>
      {rows.length === 0 ? (
        <p className="text-muted">{t("soft.nothing_here")}</p>
      ) : (
        <table className="w-full">
          <thead>
            <tr>
              <th className={`${TH} pl-3`}>{t("soft.program")}</th>
              <th className={TH}>{t("admin.tab_pcs")}</th>
              <th className={TH}>{t("soft.version")}</th>
              <th className={TH} />
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => {
              const { program, has, old } = row;
              const key = `${program.name}\n${program.publisher}`;
              const open = opened === key;
              const versions = [...new Set(program.on.map((pc) => pc.version))];
              return (
                <Fragment key={key}>
                  <tr>
                    <td className={`${TD} pl-3`}>
                      <button
                        type="button"
                        aria-expanded={open}
                        className="text-left hover:underline"
                        onClick={() => setOpened(open ? undefined : key)}
                      >
                        <strong className="block break-words">{program.name}</strong>
                        <span className="text-sm text-muted">{program.publisher}</span>
                      </button>
                    </td>
                    <td className={`${TD} whitespace-nowrap`}>{`${has.length} / ${known.length}`}</td>
                    <td className={TD}>
                      <span className="mr-2">{program.latest ?? (versions.length === 1 ? versions[0] || "–" : t("soft.versions", { count: versions.length }))}</span>
                      {old.length > 0 && <Tag tone="yellow">{t("soft.old", { count: old.length })}</Tag>}
                    </td>
                    <td className={`${TD} text-right`}>{buttons(row)}</td>
                  </tr>
                  {open && (
                    <tr>
                      <td colSpan={4} className="border-b border-line bg-ground px-3 py-3">
                        <ul className="flex flex-wrap gap-x-6 gap-y-1">
                          {program.on.map((pc, i) => (
                            <li key={`${pc.agent_pk} ${i}`}>
                              <strong>{nameOf(pc.agent_pk)}</strong> {pc.version}
                              {pc.scope === "user" && <span className="text-muted"> ({t("soft.for_user")})</span>}
                            </li>
                          ))}
                        </ul>
                        {may && !program.protected && (
                          <p className="mt-2.5 flex flex-wrap items-center gap-3 text-sm">
                            {program.winget_id === null ? t("soft.not_linked") : t("soft.linked", { id: program.winget_id })}
                            <Button small kind="secondary" onClick={() => setDialog({ kind: "link", program })}>
                              {t(program.winget_id === null ? "soft.link" : "soft.link_other")}
                            </Button>
                          </p>
                        )}
                      </td>
                    </tr>
                  )}
                </Fragment>
              );
            })}
          </tbody>
        </table>
      )}
      {unknown.length > 0 && (
        <p className="mt-4 text-muted">
          {t("soft.unknown", { names: unknown.map((pc) => (pc.error === null ? pc.pc_name : `${pc.pc_name} (${errorText(pc.error)})`)).join(", ") })}
        </p>
      )}
      {known.some((pc) => pc.truncated) && <p className="mt-2 text-muted">{t("soft.truncated")}</p>}
    </>
  );
}

function Orders({ orders, may, working, pcs, nameOf, onCancel, onAgain, canRepeat }: Shared & {
  orders: api.Row[][];
  /** Without a computer: all of the order. */
  onCancel: (rows: api.Row[], pk: string | null) => void;
  onAgain: (rows: api.Row[]) => void;
  canRepeat: (rows: api.Row[]) => boolean;
}) {
  if (orders.length === 0) return <Empty icon="list" title={t("soft.no_orders_title")} text={t("soft.no_orders_text")} />;
  const open = orders.filter((rows) => rows.some(isOpen));
  // The result of the last one stays in sight.
  const large = open.length > 0 ? open : orders.slice(0, 1);
  const rest = orders.filter((rows) => !large.includes(rows));
  return (
    <>
      {large.map((rows) => {
        const [first] = rows as [api.Row];
        const [done, bad, on] = [rows.filter(isDone), rows.filter(isBad), rows.some(isOpen)];
        const title = `${titleOf(first)}: ${done.length} / ${rows.length}`;
        const kind = first.action === "install" ? "install" : "remove";
        return (
          <section key={first.order_id} aria-label={title} className="mb-8">
            <Banner
              tone={on ? "bg-link text-white" : bad.length > 0 ? "bg-danger text-white" : "bg-green text-white"}
              title={title}
              text={t(on ? `soft.now_${kind}` : bad.length > 0 ? "soft.end_bad" : `soft.end_${kind}`)}
            >
              {on && may && (
                <Button kind="on" disabled={working} onClick={() => onCancel(rows, null)}>
                  {t("soft.cancel_rest")}
                </Button>
              )}
            </Banner>
            <ul className="grid grid-cols-[repeat(auto-fill,minmax(9.375rem,1fr))] gap-1.5">
              {rows.map((row) => {
                const pc = pcs.find((p) => p.agent_pk === row.agent_pk);
                return (
                  <li
                    key={row.agent_pk}
                    className={`relative flex min-h-21 flex-col justify-between gap-1 overflow-hidden rounded-md px-3 py-2.5 ${TILES[row.state] ?? "bg-ground text-muted"}`}
                  >
                    <strong className="truncate font-tall text-[1.625rem] leading-none font-extrabold">{nameOf(row.agent_pk)}</strong>
                    <span className="text-sm leading-tight font-semibold">{rowText(row, pc?.online === true)}</span>
                    {row.state === "sending" && (
                      <progress className="absolute inset-x-0 bottom-0 h-1.5! w-full rounded-none! bg-transparent!" max={100} value={row.percent} />
                    )}
                  </li>
                );
              })}
            </ul>
            {bad.length > 0 && (
              <p className="mt-4 flex flex-wrap items-center gap-x-3 gap-y-2">
                <span>
                  <strong>{t("soft.bad_count", { count: bad.length })}</strong> {t("soft.bad_help")}
                </span>
                {may && canRepeat(rows) && (
                  <Button small kind="secondary" icon="refresh" disabled={working} onClick={() => onAgain(bad)}>
                    {t("soft.again")}
                  </Button>
                )}
              </p>
            )}
          </section>
        );
      })}
      {rest.length > 0 && (
        <>
          <h2 className="mb-2 text-lg font-extrabold">{t("soft.before")}</h2>
          <table className="w-full tabular-nums">
            <thead>
              <tr>
                <th className={`${TH} pl-3`}>{t("soft.program")}</th>
                <th className={TH}>{t("soft.order")}</th>
                <th className={TH}>{t("soft.result")}</th>
                <th className={`${TH} text-right!`}>{t("soft.time")}</th>
              </tr>
            </thead>
            <tbody>
              {rest.map((rows) => {
                const [first] = rows as [api.Row];
                const [done, bad] = [rows.filter(isDone), rows.filter(isBad)];
                const [only] = bad;
                return (
                  <tr key={first.order_id}>
                    <td className={`${TD} pl-3 font-bold`}>{titleOf(first)}</td>
                    <td className={TD}>{t(first.action === "install" ? "soft.install" : "soft.remove")}</td>
                    <td className={TD}>
                      <Tag tone={bad.length > 0 ? "red" : done.length === rows.length ? "green" : "grey"}>
                        {only !== undefined && rows.length === 1
                          ? `${nameOf(only.agent_pk)}: ${rowText(only, true)}`
                          : t("soft.done_of", { done: done.length, total: rows.length })}
                      </Tag>
                    </td>
                    <td className={`${TD} text-right`}>{whenText(first.created_ms)}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </>
      )}
    </>
  );
}
