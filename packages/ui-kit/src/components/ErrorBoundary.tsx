import { Component, type ReactNode } from "react";
import { t, type TextKey } from "../i18n";
import { Button } from "./Button";
import { Desks } from "./Mark";

/** Eighteen computers, one of them is not well. */
const ONE_OFF = Array.from({ length: 18 }, (_, i) => i !== 7);

/** A whole window that only says what went wrong. */
export function Broken({ title, children, actions }: { title: string; children: ReactNode; actions: ReactNode }) {
  return (
    <main role="alert" className="flex h-full flex-col items-start justify-center gap-5 overflow-y-auto px-16 py-8 max-sm:px-6">
      <div aria-hidden>
        <Desks on={ONE_OFF} label="" className="h-4.5" />
      </div>
      <h1 className="text-[2.5rem] leading-[1.1] font-extrabold tracking-tight">{title}</h1>
      <div className="max-w-xl space-y-5 text-lg">{children}</div>
      <div className="flex flex-wrap gap-2">{actions}</div>
    </main>
  );
}

/** An error while drawing must not leave a white window that cannot even be closed. */
export class ErrorBoundary extends Component<{ children: ReactNode; text?: TextKey }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <Broken
        title={t("common.crashed")}
        actions={
          <Button icon="refresh" onClick={() => location.reload()}>
            {t("common.reload")}
          </Button>
        }
      >
        <p>{t(this.props.text ?? "common.crashed_text")}</p>
      </Broken>
    );
  }
}
