import { Button, errorText, Modal, t, TextField } from "@linor/ui-kit";
import { useState } from "react";
import * as api from "../api";
import { useStore } from "../store";

const pad = (n: number) => String(n).padStart(2, "0");
const today = () => {
  const now = new Date();
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
};
const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

function resultText({ error, files, skipped, unmarked }: api.PcFiles): string {
  if (error !== null) return errorText(error);
  const parts = [t("files.count", { count: files })];
  if (skipped > 0) parts.push(t("files.skipped", { count: skipped }));
  if (unmarked > 0) parts.push(t("files.unmarked", { count: unmarked }));
  return parts.join(", ");
}

/** Sends files to the students (7.4.6) or brings their works (7.4.7). */
export function FilesModal({ collect, targets, pcs, onClose }: {
  collect: boolean;
  targets: api.Targets;
  pcs: api.PcInfo[];
  onClose: () => void;
}) {
  const run = useStore((s) => s.run);
  const [folder, setFolder] = useState(collect ? "Topshiriq" : "Dars");
  const [paths, setPaths] = useState<string[]>([]);
  const [working, setWorking] = useState(false);
  const [results, setResults] = useState<api.PcFiles[]>();
  /** Where the works are. */
  const [dir, setDir] = useState<string>();
  const [doubled, setDoubled] = useState<string[]>([]);

  const start = async () => {
    setWorking(true);
    setResults(undefined);
    await run(async () => {
      if (collect) {
        const done = await api.filesCollect(targets, folder, today());
        setDir(done.pcs.some((pc) => pc.files > 0) ? done.dir : undefined);
        setDoubled(done.doubled);
        setResults(done.pcs);
      } else {
        setResults(await api.filesPush(targets, paths, folder));
      }
    });
    setWorking(false);
  };
  const name = (pk: string) => pcs.find((p) => p.agent_pk === pk)?.pc_name ?? pk;
  // The whole room was meant, but these computers got nothing.
  const missed =
    results && targets === "all" ? pcs.filter((pc) => !results.some((r) => r.agent_pk === pc.agent_pk)) : [];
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
          {dir !== undefined && (
            <Button kind="secondary" onClick={() => void run(() => api.filesOpen(dir))}>
              {t("files.open_folder")}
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
