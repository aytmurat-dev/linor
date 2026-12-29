import { Button, errorText, Icon, IconButton, Note, t, TextField } from "@linor/ui-kit";
import { useEffect, useRef, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { PageHead } from "./PageHead";

const pad = (n: number) => String(n).padStart(2, "0");
const today = () => {
  const now = new Date();
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
};
/** A name for a folder, so without a colon. */
const timeOf = (ms: number) => `${pad(new Date(ms).getHours())}-${pad(new Date(ms).getMinutes())}`;
const POLL_MS = 1000;
const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

function resultText({ done, error, files, skipped, unmarked }: api.PcFiles): string {
  // What came before a failure is there.
  if (error !== null && files + skipped === 0) return errorText(error);
  if (!done && files + skipped === 0) return t("files.waiting");
  const parts = [t("files.count", { count: files })];
  if (skipped > 0) parts.push(t("files.skipped", { count: skipped }));
  if (unmarked > 0) parts.push(t("files.unmarked", { count: unmarked }));
  if (error !== null) parts.push(errorText(error));
  return parts.join(", ");
}

/** The result of the present or the last transfer, computer by computer. */
function Results({ shown, name, missed }: { shown: api.Transfer; name: (pk: string) => string; missed: api.PcInfo[] }) {
  const total = shown.size * shown.pcs.length;
  return (
    <div className="mt-6">
      {shown.running && (
        <>
          <p className="font-semibold">
            {t("files.progress", {
              done: shown.pcs.filter((pc) => pc.done).length,
              count: shown.pcs.length,
              mb: Math.round(shown.bytes / 1e6),
            })}
          </p>
          {total > 0 && (
            <progress className="mt-1.5 w-full" aria-label={t("files.working")} value={shown.bytes} max={total} />
          )}
        </>
      )}
      {shown.doubled.length > 0 && (
        <Note role="alert" className="mt-3">
          {t("files.doubled", { names: shown.doubled.join(", ") })}
        </Note>
      )}
      <table className="mt-3 w-full text-left">
        <tbody>
          {shown.pcs.map((pc) => (
            <tr key={pc.agent_pk} className="border-b border-line">
              <th scope="row" className="py-2 pr-4 font-bold whitespace-nowrap">
                {name(pc.agent_pk)}
              </th>
              <td className={`w-full py-2 ${pc.error !== null ? "text-danger" : pc.done ? "text-ok" : "text-muted"}`}>{resultText(pc)}</td>
            </tr>
          ))}
          {missed.map((pc) => (
            <tr key={pc.agent_pk} className="border-b border-line">
              <th scope="row" className="py-2 pr-4 font-bold whitespace-nowrap">
                {pc.pc_name}
              </th>
              <td className="py-2 text-warn">{t("files.not_in_lesson")}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const TITLE = "mb-5 flex items-center gap-2.5 border-b-3 pb-3 text-xl leading-tight font-extrabold";

/** Sends files to the students (7.4.6) and brings their works (7.4.7). */
export function FilesPanel({ targets, pcs, startedMs }: {
  targets: api.Targets;
  pcs: api.PcInfo[];
  /** Begin of the lesson. */
  startedMs: number;
}) {
  const run = useStore((s) => s.run);
  const [pushTo, setPushTo] = useState("Dars");
  const [collectFrom, setCollectFrom] = useState("Topshiriq");
  const [paths, setPaths] = useState<string[]>([]);
  const [starting, setStarting] = useState(false);
  /** It goes on without this page, and the page finds it again. */
  const [transfer, setTransfer] = useState<api.Transfer>();
  /** Grows with every answer of a command: an older state must not replace it. */
  const answered = useRef(0);
  useEffect(() => {
    let open = true;
    const look = async () => {
      const before = answered.current;
      const now = await api.filesStatus().catch(() => undefined);
      if (open && now && before === answered.current) setTransfer(now);
    };
    void look();
    const timer = setInterval(() => void look(), POLL_MS);
    return () => {
      open = false;
      clearInterval(timer);
    };
  }, []);
  const running = transfer?.running === true;
  const working = starting || running;
  const name = (pk: string) => pcs.find((p) => p.agent_pk === pk)?.pc_name ?? pk;

  const start = async (action: () => Promise<api.Transfer>) => {
    setStarting(true);
    await run(async () => {
      const done = await action();
      answered.current += 1;
      setTransfer(done);
    });
    setStarting(false);
  };
  const choose = () =>
    run(async () => {
      const chosen = await api.chooseFiles();
      if (chosen) setPaths([...new Set([...paths, ...chosen])]);
    });

  const result = (collect: boolean) => {
    if (transfer?.collect !== collect || transfer.pcs.length === 0) return null;
    // The whole room was meant, but these computers got nothing.
    const missed =
      !working && targets === "all" ? pcs.filter((pc) => !transfer.pcs.some((r) => r.agent_pk === pc.agent_pk)) : [];
    return <Results shown={transfer} name={name} missed={missed} />;
  };
  const stop = (collect: boolean) =>
    running && transfer.collect === collect ? (
      <Button kind="dangerLine" icon="x" onClick={() => void run(api.filesCancel)}>
        {t("files.stop")}
      </Button>
    ) : null;
  /** Where the works are. */
  const dir = !working && transfer?.collect && transfer.pcs.some((pc) => pc.files > 0) ? transfer.dir : null;
  const whom = targets === "all" ? t("dock.all") : t("room.selected", { count: targets.length });
  return (
    <>
      <PageHead title={t("nav.files")} help={`${t("dock.target")}: ${whom}. ${t("files.help")}`} />
      <div className="grid items-start gap-x-12 gap-y-10 lg:grid-cols-2">
        <section aria-label={t("files.push")} className="min-w-0">
          <h2 className={`${TITLE} border-link`}>
            <Icon name="send" className="size-6" />
            {t("files.push")}
          </h2>
          <Button kind="secondary" icon="plus" disabled={working} onClick={() => void choose()}>
            {t("files.choose")}
          </Button>
          <ul className="mt-3 mb-5">
            {paths.map((path) => (
              <li key={path} title={path} className="flex items-center gap-3 border-b border-line py-1">
                <Icon name="file" />
                <span className="min-w-0 flex-1 truncate font-semibold">{fileName(path)}</span>
                <IconButton
                  icon="x"
                  label={`${t("apps.remove")}: ${fileName(path)}`}
                  disabled={working}
                  onClick={() => setPaths(paths.filter((p) => p !== path))}
                />
              </li>
            ))}
          </ul>
          <TextField
            label={t("files.folder")}
            hint={t("files.push_hint")}
            maxLength={120}
            disabled={working}
            value={pushTo}
            onChange={setPushTo}
          />
          <div className="mt-5 flex flex-wrap gap-2">
            <Button
              icon="send"
              disabled={working || pushTo.trim() === "" || paths.length === 0}
              onClick={() => void start(() => api.filesPush(targets, paths, pushTo))}
            >
              {running && !transfer.collect ? t("files.working") : t("msg.send")}
            </Button>
            {stop(false)}
          </div>
          {result(false)}
        </section>
        <section aria-label={t("files.collect")} className="min-w-0">
          <h2 className={`${TITLE} border-green`}>
            <Icon name="collect" className="size-6" />
            {t("files.collect")}
          </h2>
          <TextField
            label={t("files.folder_from")}
            hint={t("files.collect_hint")}
            maxLength={120}
            disabled={working}
            value={collectFrom}
            onChange={setCollectFrom}
          />
          <div className="mt-5 flex flex-wrap gap-2">
            <Button
              icon="collect"
              disabled={working || collectFrom.trim() === ""}
              onClick={() => void start(() => api.filesCollect(targets, collectFrom, today(), timeOf(startedMs)))}
            >
              {running && transfer.collect ? t("files.working") : t("files.do_collect")}
            </Button>
            {stop(true)}
            {dir !== null && (
              <Button kind="secondary" icon="folder" onClick={() => void run(() => api.filesOpen(dir))}>
                {t("files.open_folder")}
              </Button>
            )}
          </div>
          {result(true)}
        </section>
      </div>
    </>
  );
}
