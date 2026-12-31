import { setLang } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import { audioOpen, closeMessage, getInfo, onChanged, windowLabel, type UiInfo } from "./api";
import { createPlayer } from "./player";
import { AboutView } from "./views/AboutView";
import { AssignView, ToldView } from "./views/AssignView";
import { ControlView } from "./views/ControlView";
import { DemoView } from "./views/DemoView";
import { InstallView } from "./views/InstallView";
import { LoginView } from "./views/LoginView";
import { MenuView } from "./views/MenuView";
import { MessageView } from "./views/MessageView";
import { NoticeView } from "./views/NoticeView";
import { PendingView } from "./views/PendingView";
import { PollView } from "./views/PollView";

const close = (seq: number) => void closeMessage(seq);

/** The invisible window that plays the teacher's voice. */
function Voice() {
  useEffect(() => audioOpen(createPlayer()), []);
  return null;
}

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

  if (windowLabel() === "demo") return <DemoView info={info} />;
  if (windowLabel() === "audio") return <Voice />;
  if (!info) return null;
  switch (windowLabel()) {
    case "msg":
      return info.message && <MessageView message={info.message} onClose={close} />;
    case "notice":
      return info.notice && <NoticeView notice={info.notice} />;
    case "pending":
      return info.config && <PendingView config={info.config} />;
    case "login":
      return info.asked?.kind === "login" && <LoginView {...info.asked} />;
    case "assign":
      if (info.asked?.kind === "told") return <ToldView name={info.asked.name} />;
      return info.asked?.kind === "confirm" && <AssignView key={info.asked.student_id} name={info.asked.name} />;
    case "poll":
      return info.poll && <PollView key={info.poll.poll_id} poll={info.poll} />;
    case "install":
      return <InstallView install={info.install} sending={info.sending} />;
    case "menu":
      return <MenuView info={info} />;
    case "control":
      return <ControlView />;
    default:
      return <AboutView info={info} />;
  }
}
