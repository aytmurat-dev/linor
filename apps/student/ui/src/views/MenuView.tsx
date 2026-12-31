import { Icon, Mark, t, type IconName } from "@linor/ui-kit";
import { useEffect, useLayoutEffect, useRef } from "react";
import { menuDo, menuFit, type MenuItem, type UiInfo } from "../api";

const PLACES = { normal: undefined, lesson: "tray.pc_lesson", viewing: "tray.pc_viewing", control: "tray.pc_control" } as const;

/** The menu of the tray icon. */
export function MenuView({ info }: { info: UiInfo }) {
  const { config, student, tray, hand } = info;
  const menu = useRef<HTMLElement>(null);
  // Before the window is seen, and after every change.
  useLayoutEffect(() => {
    const fit = () => {
      if (menu.current) menuFit(menu.current.offsetHeight);
    };
    fit();
    // A name may take another line in the real font.
    void document.fonts?.ready.then(fit);
  }, [info]);
  useEffect(() => {
    const move = (e: KeyboardEvent) => {
      if (e.key === "Escape") menuDo("close");
      const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
      if (step === undefined) return;
      e.preventDefault();
      const items = [...(menu.current?.querySelectorAll("button") ?? [])];
      const now = items.findIndex((item) => item === document.activeElement);
      items.at(now < 0 ? (step > 0 ? 0 : -1) : (now + step) % items.length)?.focus();
    };
    window.addEventListener("keydown", move);
    return () => window.removeEventListener("keydown", move);
  }, []);

  const pc = config?.pc_name ?? "";
  const place = PLACES[tray] === undefined ? pc : t(PLACES[tray], { pc });
  const item = (id: MenuItem, icon: IconName | null, text: string, look = "font-bold hover:bg-ground") => (
    <button
      type="button"
      role="menuitem"
      onClick={() => menuDo(id)}
      className={`flex h-11.5 w-full items-center gap-3 rounded-lg px-3 text-left text-[1.0625rem] ${look}`}
    >
      {icon ? <Icon name={icon} className="size-5.5" /> : <Mark className="size-5.5" />}
      <span className="truncate">{text}</span>
    </button>
  );
  const quiet = "font-semibold hover:bg-ground";
  return (
    <main ref={menu} role="menu" aria-label={t("app.name")} className="bg-white p-2">
      {(student !== null || place !== "") && (
        <div className="px-3 pt-2.5 pb-3.5">
          {student !== null && <strong className="block text-xl leading-tight font-extrabold wrap-anywhere">{student}</strong>}
          <span className="text-muted">{place}</span>
        </div>
      )}
      {tray !== "normal" &&
        item("hand", "hand", t(hand ? "tray.hand_down" : "tray.hand"), hand ? "bg-sun font-bold" : undefined)}
      {info.demo === "window" && item("demo", "show", t("tray.demo"))}
      {item("submit", "send", t("tray.submit"))}
      {config?.installs === true && item("install", "plus", t("tray.install"))}
      <hr className="mx-3 my-2 border-line" />
      {item("about", null, t("tray.about"), quiet)}
      {student !== null && item("logout", "leave", t("tray.logout"), quiet)}
    </main>
  );
}
