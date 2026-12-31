import { t } from "@linor/ui-kit";
import { useLayoutEffect } from "react";
import { controlShow } from "../api";

/** Round the whole screen while the teacher uses the mouse and the keyboard. The mouse goes through it. */
export function ControlView() {
  useLayoutEffect(() => {
    document.body.style.backgroundColor = "transparent";
    controlShow();
  }, []);
  return (
    <div className="fixed inset-0 flex items-start justify-center border-4 border-control inset-ring inset-ring-white">
      <p
        role="status"
        className="-mt-1 animate-[tag_.32s_cubic-bezier(.16,1,.3,1)] rounded-b-md border border-t-0 border-white bg-control px-5.5 pt-1.75 pb-2.25 text-center text-lg leading-tight font-bold text-white"
      >
        {t("tray.control")}
      </p>
    </div>
  );
}
