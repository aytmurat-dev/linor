import { Button, Modal, t, Tag, TextField } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import * as api from "../api";
import { useLoad } from "../load";
import { useNow } from "../now";
import { useStore } from "../store";
import { minutesLeft } from "../text";
import { ConfirmModal } from "./ConfirmModal";
import { ArgsModal, mb } from "./SoftModals";

const REFRESH_MS = 3_000;

function CodeModal({ pc, code, onClose }: { pc: string; code: api.InstallCode; onClose: () => void }) {
  const left = code.until_ms - useNow();
  return (
    <Modal
      title={t("asks.code_title", { pc })}
      onClose={onClose}
      footer={
        <Button kind="secondary" onClick={onClose}>
          {t("common.close")}
        </Button>
      }
    >
      <strong className="block font-tall text-7xl leading-none font-black tracking-wide select-text">{code.code}</strong>
      <p className="mt-3">{t("asks.code_text", { pc })}</p>
      <p role="timer" className="mt-2 font-bold tabular-nums">
        {left > 0 ? t("asks.code_left", { time: minutesLeft(left) }) : t("asks.code_over")}
      </p>
    </Modal>
  );
}

function RefuseModal({ ask, onRefuse, onClose }: {
  ask: api.InstallAsk;
  onRefuse: (reason: string) => void;
  onClose: () => void;
}) {
  const [reason, setReason] = useState("");
  return (
    <ConfirmModal
      title={t("asks.refuse_title", { file: ask.file })}
      action={t("asks.refuse")}
      onConfirm={() => onRefuse(reason)}
      onClose={onClose}
    >
      <TextField
        label={t("asks.reason")}
        hint={t("asks.reason_help")}
        value={reason}
        maxLength={200}
        autoFocus
        onChange={setReason}
      />
    </ConfirmModal>
  );
}

type Dialog = { kind: "args" | "refuse"; ask: api.InstallAsk } | { kind: "code"; pc: string; code: api.InstallCode };

/** Programs that students want to install, on top of the page (12.3). */
export function InstallAsks() {
  const { run, notify, rooms } = useStore();
  const [asks, setAsks] = useState<api.InstallAsk[]>([]);
  const [own, setOwn] = useState<Record<string, string>>({});
  const [dialog, setDialog] = useState<Dialog>();
  const [working, setWorking] = useState(false);
  // Without a message: the count in the top bar tells that somebody waits.
  const { load } = useLoad(
    useCallback(async () => {
      const list = await api.installsList();
      setAsks(list);
      useStore.setState({ installAsks: list.length });
    }, []),
  );
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), REFRESH_MS);
    return () => clearInterval(timer);
  }, [load]);

  const answer = async (ask: api.InstallAsk, what: api.InstallAnswer) => {
    setDialog(undefined);
    setWorking(true);
    await run(async () => {
      const code = await api.installsAnswer(ask, what);
      if (code !== null) setDialog({ kind: "code", pc: ask.pc_name, code });
      else notify(t(what.do === "allow" ? "asks.allowed" : "asks.refused", { pc: ask.pc_name }));
    });
    await load();
    setWorking(false);
  };
  if (asks.length === 0 && dialog?.kind !== "code") return null;
  return (
    <>
      {asks.length > 0 && (
        <section aria-label={t("asks.title", { count: asks.length })} className="mb-6 rounded-lg bg-sun px-5.5 pt-5 pb-3">
          <h2 className="text-xl font-extrabold">{t("asks.title", { count: asks.length })}</h2>
          <ul className="mt-3">
            {asks.map((ask) => {
              const args = ask.args ?? own[ask.request_id] ?? null;
              const room = rooms.length > 1 ? rooms.find((r) => r.room_id === ask.room_id)?.name : undefined;
              return (
                <li key={ask.request_id} className="border-t border-ink/25 py-3.5">
                  <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
                    <div className="w-35 shrink-0">
                      <strong className="block font-tall text-3xl leading-none font-extrabold">{ask.pc_name}</strong>
                      <span>{[ask.student, room].filter(Boolean).join(", ")}</span>
                    </div>
                    <div className="min-w-0 flex-1 basis-60">
                      <strong className="block break-words">{ask.file}</strong>
                      {ask.name !== null && <span className="block break-words">{[ask.name, ask.version].filter(Boolean).join(" ")}</span>}
                      <span className="block">
                        {t("asks.about", { size: mb(ask.size), count: Math.max(1, Math.ceil(ask.left_s / 60)) })}
                      </span>
                      <span className="mt-1 block">
                        <Tag tone={ask.signer === null ? "red" : "green"}>{ask.signer ?? t("soft.unsigned")}</Tag>
                      </span>
                    </div>
                    <div className="flex flex-wrap gap-2">
                      <Button
                        icon="check"
                        disabled={working || args === null}
                        onClick={() => args !== null && void answer(ask, { do: "allow", args })}
                      >
                        {t("asks.allow")}
                      </Button>
                      {ask.code !== null ? (
                        <Button kind="secondary" icon="key" onClick={() => ask.code && setDialog({ kind: "code", pc: ask.pc_name, code: ask.code })}>
                          {t("asks.code_again")}
                        </Button>
                      ) : (
                        <Button
                          kind="secondary"
                          icon="key"
                          disabled={working || args === null}
                          onClick={() => args !== null && void answer(ask, { do: "code", args })}
                        >
                          {t("asks.code")}
                        </Button>
                      )}
                      <Button kind="bare" icon="x" disabled={working} onClick={() => setDialog({ kind: "refuse", ask })}>
                        {t("asks.refuse")}
                      </Button>
                    </div>
                  </div>
                  {ask.args === null && (
                    <p className="mt-2">
                      {args === null ? t("asks.need_args", { file: ask.file }) : t("asks.with_args", { args })}{" "}
                      <button type="button" className="font-bold underline" onClick={() => setDialog({ kind: "args", ask })}>
                        {t(args === null ? "soft.write_args" : "asks.change_args")}
                      </button>
                    </p>
                  )}
                </li>
              );
            })}
          </ul>
        </section>
      )}
      {dialog?.kind === "code" && <CodeModal pc={dialog.pc} code={dialog.code} onClose={() => setDialog(undefined)} />}
      {dialog?.kind === "refuse" && (
        <RefuseModal
          ask={dialog.ask}
          onRefuse={(reason) => void answer(dialog.ask, { do: "refuse", reason })}
          onClose={() => setDialog(undefined)}
        />
      )}
      {dialog?.kind === "args" && (
        <ArgsModal
          title={t("soft.args_title", { name: dialog.ask.file })}
          text={t("soft.args_text")}
          first={own[dialog.ask.request_id]}
          action={t("common.save")}
          onSave={(args) => {
            setOwn({ ...own, [dialog.ask.request_id]: args });
            setDialog(undefined);
          }}
          onClose={() => setDialog(undefined)}
        />
      )}
    </>
  );
}
