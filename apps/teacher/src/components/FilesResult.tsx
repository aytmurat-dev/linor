import { Button, errorText, Icon, Note, t, Tag, type TextKey } from "@linor/ui-kit";
import type { ReactNode } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { dayText, hourText } from "../text";
import { PAGE, PageHead } from "./PageHead";
import { TD, TH } from "./table";

const mb = (bytes: number) => Math.round(bytes / 1e6);

/** Something of the work is still on the computer, or there is no work. */
export const lacks = (pc: api.PcFiles): boolean => pc.done && (pc.error !== null || pc.skipped > 0 || pc.files === 0);

/** Why a file stayed. */
const leftText = ({ name, size, why }: api.LeftFile) => t(`files.left_${why}` as TextKey, { name, mb: mb(size) });

/** What a collection has brought and what not, by student (7.4.7). */
export function FilesResult({ transfer, rows, pcs, missing, onAgain, onBack }: {
  transfer: api.Transfer;
  /** Of this collection and of those that it repeats. */
  rows: api.PcFiles[];
  pcs: api.PcInfo[];
  /** Computers that can be asked again. */
  missing: number;
  onAgain: () => void;
  onBack: () => void;
}) {
  const run = useStore((s) => s.run);
  const { dir, folder, running } = transfer;
  const sum = (f: (row: api.PcFiles) => number) => rows.reduce((all, row) => all + f(row), 0);
  const skipped = sum((r) => r.skipped);
  const doubled = transfer.doubled.map((name) => ({
    name,
    on: pcs.filter((pc) => pc.student?.name === name).map((pc) => pc.pc_name),
  }));
  const state = (row: api.PcFiles | undefined, pc: api.PcInfo): ReactNode => {
    if (!row) return <Tag>{t(pc.online ? "tile.outside" : "pc.offline")}</Tag>;
    if (!row.done) return row.files === 0 && row.bytes === 0 ? <Tag>{t("files.waiting")}</Tag> : t("files.passed", { mb: mb(row.bytes) });
    if (row.error !== null)
      return (
        <>
          <Tag tone="red">{t("files.failed")}</Tag>
          <span>{errorText(row.error)}</span>
        </>
      );
    if (row.skipped > 0)
      return (
        <>
          <Tag tone="red">{t("files.some_left", { count: row.skipped })}</Tag>
          <span className="min-w-0 break-words">
            {row.left.map((file, i) => (
              <span key={i} className="block">{leftText(file)}</span>
            ))}
            {row.left.length > 0 && row.skipped > row.left.length && (
              <span className="block text-muted">{t("files.left_more", { count: row.skipped - row.left.length })}</span>
            )}
          </span>
        </>
      );
    if (row.files === 0)
      return (
        <>
          <Tag tone="yellow">{t("files.empty")}</Tag>
          <span>{t("files.empty_help", { folder })}</span>
        </>
      );
    return (
      <Tag tone="green">
        <Icon name="check" className="mr-1.5 size-3.5" />
        {t("files.ready")}
      </Tag>
    );
  };
  return (
    <main className={PAGE}>
      <PageHead
        title={t(running ? "files.collecting" : "files.result")}
        help={`${t("files.result_from", { folder, when: `${dayText(transfer.at_ms)}, ${hourText(transfer.at_ms)}` })} ${t("files.result_sum", { people: rows.filter((r) => r.files > 0).length, count: sum((r) => r.files), mb: mb(sum((r) => r.bytes)) })}`}
      >
        {dir !== null && rows.some((r) => r.files > 0) && (
          <Button icon="folder" title={dir} onClick={() => void run(() => api.filesOpen(dir))}>
            {t("files.open_folder")}
          </Button>
        )}
        <Button kind="secondary" icon="back" onClick={onBack}>{t("files.back")}</Button>
      </PageHead>
      <div className="mb-7 grid gap-2.5 empty:hidden">
        {doubled.map(({ name, on }) => (
          <Note key={name} role="alert" icon="person">
            {t("files.doubled_on", { name, pcs: on.join(", "), count: on.length })}{" "}
            <span className="font-normal">{t("files.doubled_help")}</span>
          </Note>
        ))}
        {skipped > 0 && (
          <Note tone="red">
            {t("files.skipped", { count: skipped })}. <span className="font-normal">{t("files.skipped_help")}</span>
          </Note>
        )}
      </div>
      <div className="overflow-x-auto">
        <table className="w-full min-w-160">
          <thead>
            <tr>
              {(["files.student", "files.pc", "files.taken", "files.state"] as const).map((key) => (
                <th key={key} scope="col" className={TH}>{t(key)}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {pcs.map((pc) => {
              const row = rows.find((r) => r.agent_pk === pc.agent_pk);
              return (
                <tr key={pc.agent_pk}>
                  <th scope="row" className={`${TD} text-left font-bold`}>{pc.student?.name ?? pc.pc_name}</th>
                  <td className={TD}>{pc.pc_name}</td>
                  <td className={`${TD} whitespace-nowrap`}>
                    {row && row.files > 0 ? t("files.count", { count: row.files }) : "–"}
                    {row && row.unmarked > 0 && (
                      <span className="block max-w-50 text-sm whitespace-normal text-muted">{t("files.unmarked", { count: row.unmarked })}</span>
                    )}
                  </td>
                  <td className={TD}>
                    <span className="flex items-center gap-3">{state(row, pc)}</span>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <div className="mt-6 flex flex-wrap gap-2">
        {running ? (
          <Button kind="bare" icon="x" onClick={() => void run(api.filesCancel)}>{t("files.stop")}</Button>
        ) : (
          missing > 0 && <Button kind="secondary" icon="refresh" onClick={onAgain}>{t("files.again")}</Button>
        )}
      </div>
    </main>
  );
}
