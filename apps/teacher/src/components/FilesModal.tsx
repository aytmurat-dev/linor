import { Button, errorText, Modal, t, TextField } from "@linor/ui-kit";
import { useEffect, useRef, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";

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

/** Sends files to the students (7.4.6) or brings their works (7.4.7). */
export function FilesModal({ collect: asked, targets, pcs, startedMs, onClose }: {
  collect: boolean;
  targets: api.Targets;
  pcs: api.PcInfo[];
  /** Begin of the lesson. */
  startedMs: number;
  onClose: () => void;
}) {
  const run = useStore((s) => s.run);
  const [folder, setFolder] = useState(asked ? "Topshiriq" : "Dars");
  const [paths, setPaths] = useState<string[]>([]);
  const [starting, setStarting] = useState(false);
  /** It goes on without this window, and the window finds it again. */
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
  // Another transfer may be running: then this window shows that one.
  const collect = running ? transfer.collect : asked;
  const shown = transfer?.collect === collect && transfer.pcs.length > 0 ? transfer : undefined;
  const results = shown?.pcs;
  const doubled = shown?.doubled ?? [];
  /** Where the works are. */
  const dir = !working && shown?.pcs.some((pc) => pc.files > 0) ? shown.dir : null;
  const total = shown ? shown.size * shown.pcs.length : 0;

  const start = async () => {
    setStarting(true);
    await run(async () => {
      const done = await (asked
        ? api.filesCollect(targets, folder, today(), timeOf(startedMs))
        : api.filesPush(targets, paths, folder));
      answered.current += 1;
      setTransfer(done);
    });
    setStarting(false);
  };
  const name = (pk: string) => pcs.find((p) => p.agent_pk === pk)?.pc_name ?? pk;
  // The whole room was meant, but these computers got nothing.
  const missed =
    !working && results && targets === "all" ? pcs.filter((pc) => !results.some((r) => r.agent_pk === pc.agent_pk)) : [];
  const choose = async () => {
    const chosen = await api.chooseFiles();
    if (chosen) setPaths(chosen);
  };

  return (
    <Modal
      title={t(collect ? "files.collect" : "files.push")}
      onClose={onClose}
      footer={
        <>
          <Button kind="secondary" onClick={onClose}>
            {t("common.close")}
          </Button>
          {dir !== null && (
            <Button kind="secondary" onClick={() => void run(() => api.filesOpen(dir))}>
              {t("files.open_folder")}
            </Button>
          )}
          {running && (
            <Button kind="danger" onClick={() => void run(api.filesCancel)}>
              {t("files.stop")}
            </Button>
          )}
          <Button
            disabled={working || folder.trim() === "" || (!collect && paths.length === 0)}
            onClick={() => void start()}
          >
            {working ? t("files.working") : t(collect ? "files.do_collect" : "msg.send")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        {!collect && (
          <div>
            <Button kind="secondary" disabled={working} onClick={() => void choose()}>
              {t("files.choose")}
            </Button>
            <ul className="mt-2 max-h-32 overflow-y-auto">
              {paths.map((path) => (
                <li key={path} title={path} className="truncate">
                  {fileName(path)}
                </li>
              ))}
            </ul>
          </div>
        )}
        <TextField
          label={t("files.folder")}
          hint={t(collect ? "files.collect_hint" : "files.push_hint")}
          maxLength={120}
          disabled={working}
          value={folder}
          onChange={setFolder}
        />
        {running && shown && (
          <div>
            <p>
              {t("files.progress", {
                done: shown.pcs.filter((pc) => pc.done).length,
                count: shown.pcs.length,
                mb: Math.round(shown.bytes / 1e6),
              })}
            </p>
            {total > 0 && (
              <progress className="w-full" aria-label={t("files.working")} value={shown.bytes} max={total} />
            )}
          </div>
        )}
        {doubled.length > 0 && (
          <p role="alert" className="rounded-md bg-warn/10 p-3 text-warn">
            {t("files.doubled", { names: doubled.join(", ") })}
          </p>
        )}
        {results && (
          <table className="w-full text-left">
            <tbody>
              {results.map((pc) => (
                <tr key={pc.agent_pk} className="border-t border-line">
                  <th scope="row" className="py-1 pr-3 font-medium">
                    {name(pc.agent_pk)}
                  </th>
                  <td className={`py-1 ${pc.error === null ? "" : "text-danger"}`}>{resultText(pc)}</td>
                </tr>
              ))}
              {missed.map((pc) => (
                <tr key={pc.agent_pk} className="border-t border-line">
                  <th scope="row" className="py-1 pr-3 font-medium">
                    {pc.pc_name}
                  </th>
                  <td className="py-1 text-warn">{t("files.not_in_lesson")}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </Modal>
  );
}
