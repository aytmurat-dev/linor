import { Button, errorText, Icon, IconButton, Note, Segments, t, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ClassGrid, seatOrder, SeatTile } from "./ClassGrid";
import { FilesResult, lacks } from "./FilesResult";
import { HEAD } from "./LessonParts";
import { Split } from "./PageHead";

const pad = (n: number) => String(n).padStart(2, "0");
const today = () => {
  const now = new Date();
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
};
/** A name for a folder, so without a colon. */
const timeOf = (ms: number) => `${pad(new Date(ms).getHours())}-${pad(new Date(ms).getMinutes())}`;
const POLL_MS = 1000;
const sizeText = (bytes: number) => (bytes < 1e6 ? `${Math.ceil(bytes / 1e3)} KB` : `${(bytes / 1e6).toFixed(1)} MB`);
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

/** Sends files to the students (7.4.6) and brings their works (7.4.7). */
export function FilesPanel({ snapshot, active }: {
  snapshot: api.RoomSnapshot;
  /** The page is in sight. */
  active: boolean;
}) {
  const { pcs, lesson } = snapshot;
  const mine = lesson?.mine === true;
  const run = useStore((s) => s.run);
  const [side, setSide] = useState<"push" | "collect">("push");
  const [folders, setFolders] = useState({ push: "Dars", collect: "Topshiriq" });
  const [paths, setPaths] = useState<string[]>([]);
  const [sizes, setSizes] = useState<Record<string, number>>({});
  /** Computers that are left out. */
  const [out, setOut] = useState<string[]>([]);
  const [starting, setStarting] = useState(false);
  /** It goes on without this page, and the page finds it again. */
  const [transfer, setTransfer] = useState<api.Transfer>();
  /** What earlier collections brought that the present one repeats in part. */
  const [kept, setKept] = useState<api.PcFiles[]>([]);
  /** The result in full: opens by itself when something has not come. */
  const [detail, setDetail] = useState(false);
  /** Grows with every answer of a command: an older state must not replace it. */
  const answered = useRef(0);
  useEffect(() => {
    if (!active) return;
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
  }, [active]);
  const collect = side === "collect";
  const running = transfer?.running === true;
  const working = starting || running;
  const add = useCallback((more: string[]) => {
    setPaths((now) => [...new Set([...now, ...more])]);
    // A size that is not known is not shown; sending tells what is wrong with the file.
    void api.filesSizes(more).then(
      (found) => setSizes((now) => ({ ...now, ...found })),
      () => undefined,
    );
  }, []);
  const takes = active && !collect && !working;
  useEffect(() => {
    if (!takes) return;
    const stop = api.onFilesDropped(add);
    return () => void stop.then((f) => f());
  }, [takes, add]);

  const usable = pcs.filter((pc) => pc.in_lesson);
  const chosen = usable.filter((pc) => !out.includes(pc.agent_pk));
  // "All" is also for a computer that comes while the list is read.
  const targets: api.Targets = chosen.length === usable.length ? "all" : chosen.map((pc) => pc.agent_pk);
  const folder = folders[side];
  /** The transfer that belongs to this side. */
  const shown = transfer?.collect === collect && transfer.pcs.length > 0 ? transfer : undefined;

  const collectFrom = async (from: api.Targets, name: string) => {
    const done = await api.filesCollect(from, name, today(), timeOf(lesson?.started_ms ?? 0));
    if (done.doubled.length > 0 || done.pcs.some(lacks)) setDetail(true);
    return done;
  };
  const begin = async (work: () => Promise<api.Transfer>) => {
    setStarting(true);
    await run(async () => {
      const done = await work();
      answered.current += 1;
      setTransfer(done);
    });
    setStarting(false);
  };
  const start = () => {
    setKept([]);
    return begin(() => (collect ? collectFrom(targets, folder) : api.filesPush(targets, paths, folder)));
  };
  const rows = [...kept.filter((old) => !transfer?.pcs.some((pc) => pc.agent_pk === old.agent_pk)), ...(transfer?.pcs ?? [])];
  const missing = chosen.map((pc) => pc.agent_pk).filter((pk) => rows.find((r) => r.agent_pk === pk && !lacks(r)) === undefined);
  const again = (name: string) => {
    setKept(rows);
    return begin(() => collectFrom(missing, name));
  };
  const choose = () =>
    run(async () => {
      const files = await api.chooseFiles();
      if (files) add(files);
    });

  const good = (pc: api.PcFiles) => pc.done && pc.error === null && pc.files > 0;
  const says = () => {
    if (!mine) return errorText("no_lesson");
    if (!shown) return t("files.pick_help");
    if (shown.running)
      return t("files.progress", {
        done: shown.pcs.filter((pc) => pc.done).length,
        count: shown.pcs.length,
        mb: Math.round(shown.bytes / 1e6),
      });
    return t(collect ? "files.collected" : "files.pushed", { count: shown.pcs.filter(good).length, total: shown.pcs.length });
  };
  const total = shown ? shown.size * shown.pcs.length : 0;
  const tile = (pc: api.PcInfo) => {
    const result = shown?.pcs.find((r) => r.agent_pk === pc.agent_pk);
    const left = out.includes(pc.agent_pk);
    if (result)
      return {
        fill: good(result) ? (collect ? ("green" as const) : ("link" as const)) : undefined,
        tone: result.error !== null ? ("bad" as const) : ("plain" as const),
        text: resultText(result),
      };
    if (!pc.online) return { tone: "off" as const, text: t("pc.offline") };
    if (!pc.in_lesson) return { tone: "off" as const, text: t("tile.outside") };
    return left ? { tone: "out" as const, text: t("files.left_out") } : { text: "" };
  };
  /** Where the works are. */
  const dir = collect && !working && shown?.pcs.some((pc) => pc.files > 0) ? shown.dir : null;
  if (detail && shown && collect)
    return (
      <FilesResult
        transfer={shown}
        rows={rows}
        pcs={seatOrder(pcs)}
        missing={mine && !starting ? missing.length : 0}
        onAgain={() => void again(shown.folder)}
        onBack={() => setDetail(false)}
      />
    );
  return (
    <Split
      title={t("nav.files")}
      choice={
        <Segments
          label={t("files.what")}
          value={side}
          options={[
            { value: "push", text: t("files.push"), icon: "send" },
            { value: "collect", text: t("files.collect"), icon: "collect" },
          ]}
          onChange={setSide}
        />
      }
      sideLabel={t("files.settings")}
      side={
        <>
          {!collect && (
            <section>
              <h2 className={HEAD}>{t("files.list")}</h2>
              <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-md border-[1.5px] border-dashed border-field p-4">
                <span className="text-muted">{t("files.drop")}</span>
                <Button kind="secondary" small icon="plus" disabled={working} onClick={() => void choose()}>
                  {t("files.choose")}
                </Button>
              </div>
              <ul>
                {paths.map((path) => (
                  <li key={path} title={path} className="flex min-h-11.5 animate-in items-center gap-2.5 border-b border-line">
                    <Icon name="file" />
                    <span className="min-w-0 flex-1 font-semibold break-words">{fileName(path)}</span>
                    {sizes[path] !== undefined && <span className="shrink-0 text-sm text-muted">{sizeText(sizes[path])}</span>}
                    <IconButton
                      icon="x"
                      label={`${t("apps.remove")}: ${fileName(path)}`}
                      className="-mr-2.25 size-9! text-muted hover:text-danger"
                      disabled={working}
                      onClick={() => setPaths(paths.filter((p) => p !== path))}
                    />
                  </li>
                ))}
              </ul>
            </section>
          )}
          <TextField
            className="[&>label]:text-lg [&>label]:font-extrabold"
            label={t(collect ? "files.folder_from" : "files.folder")}
            hint={t(collect ? "files.collect_hint" : "files.push_hint")}
            maxLength={120}
            disabled={working}
            value={folder}
            onChange={(name) => setFolders({ ...folders, [side]: name })}
          />
          <div className="flex flex-col gap-2">
            {running ? (
              <Button kind="dangerLine" icon="x" className="min-h-13" onClick={() => void run(api.filesCancel)}>
                {t("files.stop")}
              </Button>
            ) : (
              <Button
                className="min-h-13 text-lg"
                disabled={!mine || starting || chosen.length === 0 || folder.trim() === "" || (!collect && paths.length === 0)}
                onClick={() => void start()}
              >
                {starting ? t("common.wait") : t(collect ? "files.collect_from" : "files.push_to", { count: chosen.length })}
              </Button>
            )}
            {dir !== null && (
              <Button kind="secondary" icon="folder" title={dir} onClick={() => void run(() => api.filesOpen(dir))}>
                {t("files.open_folder")}
              </Button>
            )}
            {collect && shown && !starting && (
              <Button kind="secondary" icon="list" onClick={() => setDetail(true)}>
                {t("files.show_result")}
              </Button>
            )}
          </div>
          <p className="mt-auto text-[0.90625rem] text-muted">{t("files.help")}</p>
        </>
      }
    >
      <p role="status" className="mt-2 text-muted">{says()}</p>
      {shown?.running && total > 0 && (
        <progress className="mt-2 w-full" aria-label={t("files.working")} value={shown.bytes} max={total} />
      )}
      {shown && shown.doubled.length > 0 && (
        <Note role="alert" className="mt-4">
          {t("files.doubled", { names: shown.doubled.join(", ") })}
        </Note>
      )}
      <div className="mt-6">
        <ClassGrid label={t("nav.files")}>
          {seatOrder(pcs).map((pc, i) => (
            <SeatTile
              key={pc.agent_pk}
              i={i}
              pc={pc}
              {...tile(pc)}
              pressed={pc.in_lesson && !out.includes(pc.agent_pk)}
              disabled={working || !pc.in_lesson}
              onClick={() => {
                const pk = pc.agent_pk;
                // The old result would hide who is left out.
                setTransfer(undefined);
                setOut(out.includes(pk) ? out.filter((x) => x !== pk) : [...out, pk]);
              }}
            />
          ))}
        </ClassGrid>
      </div>
    </Split>
  );
}
