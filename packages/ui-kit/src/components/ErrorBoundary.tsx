import { Component, type ReactNode } from "react";
import { t } from "../i18n";
import { Button } from "./Button";

/** An error while drawing must not leave a white window that cannot even be closed. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <main role="alert" className="flex h-full flex-col items-center justify-center gap-4 p-6">
        <p>{t("common.crashed")}</p>
        <Button onClick={() => location.reload()}>{t("common.reload")}</Button>
      </main>
    );
  }
}
