import { setLang } from "@linor/ui-kit";
import { useCallback, useEffect, useState } from "react";
import { closeWindow, getInfo, onChanged, windowLabel, type UiInfo } from "./api";
import { AboutView } from "./views/AboutView";
import { MessageView } from "./views/MessageView";
import { PendingView } from "./views/PendingView";

export function App() {
  const [info, setInfo] = useState<UiInfo | null>(null);

  useEffect(() => {
    let active = true;
    const load = async () => {
      const next = await getInfo();
      if (!active) return;
      setLang(next.config?.lang ?? "");
      setInfo(next);
    };
    // Subscribe first: a change between the two calls must not be lost.
    const unlisten = onChanged(() => void load());
    void unlisten.then(load);
    return () => {
      active = false;
      void unlisten.then((stop) => stop());
    };
  }, []);

  const close = useCallback(() => void closeWindow(), []);

  if (!info) return null;
  switch (windowLabel()) {
    case "msg":
      return info.message && <MessageView message={info.message} onClose={close} />;
    case "pending":
      return info.config && <PendingView config={info.config} />;
    default:
      return <AboutView info={info} />;
  }
}
