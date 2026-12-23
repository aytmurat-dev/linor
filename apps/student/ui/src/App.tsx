import { setLang } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import { closeMessage, getInfo, onChanged, windowLabel, type UiInfo } from "./api";
import { AboutView } from "./views/AboutView";
import { DemoView } from "./views/DemoView";
import { MessageView } from "./views/MessageView";
import { PendingView } from "./views/PendingView";

const close = (seq: number) => void closeMessage(seq);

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

  if (windowLabel() === "demo") return <DemoView />;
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
