import { setLang } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import {
  answerPoll,
  closeMessage,
  confirmLogin,
  getInfo,
  onChanged,
  openFolder,
  windowLabel,
  type UiInfo,
} from "./api";
import { AboutView } from "./views/AboutView";
import { AssignView } from "./views/AssignView";
import { DemoView } from "./views/DemoView";
import { LoginView } from "./views/LoginView";
import { MessageView } from "./views/MessageView";
import { PendingView } from "./views/PendingView";
import { PollView } from "./views/PollView";

const close = (seq: number) => void closeMessage(seq);
const open = () => void openFolder();
const confirm = (ok: boolean) => void confirmLogin(ok);
const answer = (id: string, option: number | null) => void answerPoll(id, option);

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
      return info.message && <MessageView message={info.message} onClose={close} onOpen={open} />;
    case "pending":
      return info.config && <PendingView config={info.config} />;
    case "login":
      return info.login && <LoginView list={info.login} />;
    case "assign":
      return info.assign !== null && <AssignView name={info.assign} onAnswer={confirm} />;
    case "poll":
      return info.poll && <PollView key={info.poll.poll_id} poll={info.poll} onAnswer={answer} />;
    default:
      return <AboutView info={info} />;
  }
}
