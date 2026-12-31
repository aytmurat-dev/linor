import { Button, Icon, IconButton, Pop, t, type IconName } from "@linor/ui-kit";
import { useEffect, useState, type ReactNode } from "react";
import * as api from "../api";
import { useStore, type Look } from "../store";
import { useVisibleCards } from "../visible";
import { Check } from "./Check";
import { ClassGrid, column, COLUMNS, useDrag, useSeats } from "./ClassGrid";
import type { Act } from "./LessonParts";
import { PcCard, pcNotes, type Help } from "./PcCard";
import { POWER_DELAY_S, Rail } from "./Rail";

const [ZOOM_MIN, ZOOM_MAX, ZOOM_STEP] = [120, 420, 30];

/** A button at the right of the lower bar with its list above it. */
function Aside({ icon, color, text, open, onToggle, children }: {
  icon: IconName;
  color: string;
  text: string;
  open: boolean;
  onToggle: () => void;
  children: ReactNode;
}) {
  return (
    <div className="relative">
      <Button kind="bare" small icon={icon} className={color} aria-expanded={open} onClick={onToggle}>
        {text}
      </Button>
      {open && (
        <Pop title={text} onClose={onToggle} className="absolute right-0 bottom-full z-21 mb-2 w-95">
          {children}
        </Pop>
      )}
    </div>
  );
}

/** All the screens of the room, live, and what is done with the chosen ones (2.8.2). */
export function RoomScreens({ snapshot, launchers, onLaunchers, send, onAssign, children }: {
  snapshot: api.RoomSnapshot;
  launchers: api.LauncherInfo[] | undefined;
  onLaunchers: () => void;
  send: Act;
  /** Tells who sits at this computer. */
  onAssign: (pc: api.PcInfo) => void;
  /** Messages above the screens. */
  children?: ReactNode;
}) {
  const { run, openPage, look, selection } = useStore();
  const { pcs, quiz, exam, lesson } = snapshot;
  const mine = lesson?.mine === true;
  /** What is open: `sort`, `trouble`, `far`, or a sheet of one tile. */
  const [open, setOpen] = useState<string | { pk: string; sheet: "sites" | "notes" }>();
  /** Raised hands that the teacher has looked at. */
  const [seen, setSeen] = useState<string[]>([]);
  const seats = useSeats(pcs);
  const drag = useDrag((a, b) => void seats.swap(a, b));
  const cards = useVisibleCards(pcs.map((pc) => pc.agent_pk), look.sort);

  const setLook = (next: Partial<Look>) => useStore.setState({ look: { ...look, ...next } });
  const setSelection = (next: string[]) => useStore.setState({ selection: next });
  // A computer may leave the room while it is chosen.
  const selected = selection.filter((pk) => pcs.some((pc) => pc.agent_pk === pk));
  const usable = pcs.filter((pc) => pc.in_lesson).map((pc) => pc.agent_pk);
  const allChosen = usable.every((pk) => selected.includes(pk));

  const inRoom = look.sort === "seat";
  const { compare } = new Intl.Collator("uz", { numeric: true });
  const label = (pc: api.PcInfo) => pc.student?.name ?? pc.pc_name;
  // Those without a student come last both ways.
  const list = inRoom
    ? seats.list
    : [...pcs].sort(
        (a, b) => Number(!a.student) - Number(!b.student) || compare(label(a), label(b)) * (look.sort === "az" ? 1 : -1),
      );
  const troubled = pcs.map((pc) => ({ pc, note: pcNotes(pc, exam)[0] })).filter((x) => x.note !== undefined);
  const far = pcs.filter((pc) => pc.online && pc.path === "net").length;

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const at = e.target;
      if (at instanceof HTMLTextAreaElement || at instanceof HTMLSelectElement) return;
      if (at instanceof HTMLInputElement && !["checkbox", "range"].includes(at.type)) return;
      // Whatever is open above the screens takes the keys first.
      if (document.querySelector('[role="dialog"]')) return;
      if (e.ctrlKey && e.code === "KeyA") {
        e.preventDefault();
        useStore.setState({ selection: usable });
      } else if (e.key === "Escape") {
        if (open === undefined) useStore.setState({ selection: [] });
        else setOpen(undefined);
      }
    };
    // Before the sheet that this key closes is gone.
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  });

  const handOf = (pc: api.PcInfo) => `${pc.agent_pk} ${pc.hand_ms ?? ""}`;
  const pick = (pc: api.PcInfo) => {
    const pk = pc.agent_pk;
    setOpen(undefined);
    if (pc.hand_ms !== null) setSeen([...seen, handOf(pc)]);
    setSelection(selected.includes(pk) ? selected.filter((x) => x !== pk) : [...selected, pk]);
  };
  const help = (pc: api.PcInfo, what: Help) => {
    setOpen(undefined);
    if (what === "history") return openPage("history");
    if (what === "assign") return onAssign(pc);
    if (what === "relock") return void send(() => api.lockSet([pc.agent_pk], { on: true }), (count) => t("rail.locked", { count }));
    void send(
      () => api.powerSend([pc.agent_pk], "restart", POWER_DELAY_S),
      (count) => t("power.sent_restart", { count }),
    );
  };
  const zoom = (by: number) =>
    setLook({ fit: false, zoom: Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, look.zoom + by)) });
  const toggle = (what: string) => setOpen(open === what ? undefined : what);

  const tiles = list.map((pc, i) => {
    const pk = pc.agent_pk;
    const sheet = typeof open === "object" && open.pk === pk ? open.sheet : undefined;
    return (
      <div key={pk} className={inRoom ? column(i) : ""}>
        <PcCard
          pc={pc}
          quiz={quiz}
          exam={exam}
          launchers={launchers ?? []}
          look={look}
          selected={selected.includes(pk)}
          aimed={drag.aim === pk}
          at={i}
          rows={Math.ceil(list.length / COLUMNS)}
          seen={seen.includes(handOf(pc))}
          open={sheet}
          drag={inRoom ? drag.props(pk) : undefined}
          onPick={() => pick(pc)}
          onView={mine ? () => void run(() => api.viewWindow(pk)) : undefined}
          onKeyDown={(e) => inRoom && seats.keyDown(e, pk)}
          onOpen={(next) => setOpen(next && { pk, sheet: next })}
          onHelp={(what) => help(pc, what)}
          onSites={() => openPage("web")}
        />
      </div>
    );
  });
  const width = look.fit ? undefined : look.zoom;
  return (
    <main className="flex min-h-0 flex-1 bg-ground">
      <Rail
        snapshot={snapshot}
        chosen={pcs.filter((pc) => selected.includes(pc.agent_pk))}
        launchers={launchers}
        onLaunchers={onLaunchers}
        send={send}
      />
      <div className="flex min-w-0 flex-1 flex-col">
        <h1 className="sr-only">{t("nav.screens")}</h1>
        <div ref={cards} className="relative min-h-0 flex-1 overflow-auto px-6.5 pt-5 pb-6.5 max-lg:px-4">
          <div className="mb-4.5 flex flex-col gap-2 empty:hidden">{children}</div>
          {inRoom ? (
            pcs.length > 0 && (
              <ClassGrid label={t("nav.screens")} width={width}>
                {tiles}
              </ClassGrid>
            )
          ) : (
            <div
              className="grid gap-x-3.5 gap-y-5 pt-1"
              style={{ gridTemplateColumns: width === undefined ? `repeat(${COLUMNS}, minmax(0, 1fr))` : `repeat(auto-fill, ${width}px)` }}
            >
              {tiles}
            </div>
          )}
        </div>
        <div
          role="toolbar"
          aria-label={t("look.label")}
          className="relative z-7 flex min-h-15.5 shrink-0 flex-wrap items-center gap-x-5.5 gap-y-2 border-t-[1.5px] border-ink bg-white px-6.5 py-2 text-[0.9375rem] font-bold max-lg:px-4"
        >
          <span className="flex items-center gap-1">
            <IconButton icon="minus" label={t("look.smaller")} className="w-9!" onClick={() => zoom(-ZOOM_STEP)} />
            <input
              type="range"
              aria-label={t("look.size")}
              min={ZOOM_MIN}
              max={ZOOM_MAX}
              step={10}
              value={look.zoom}
              onChange={(e) => setLook({ fit: false, zoom: Number(e.target.value) })}
              className="w-29 accent-ink"
            />
            <IconButton icon="plus" label={t("look.larger")} className="w-9!" onClick={() => zoom(ZOOM_STEP)} />
            <Button
              kind={look.fit ? "primary" : "secondary"}
              small
              icon="fit"
              aria-pressed={look.fit}
              title={t("look.fit_help")}
              className="ml-1"
              onClick={() => setLook({ fit: true, zoom: 180 })}
            >
              {t("look.fit")}
            </Button>
          </span>
          <div className="relative">
            <Button
              kind="secondary"
              small
              icon="sort"
              aria-haspopup="menu"
              aria-expanded={open === "sort"}
              className={`min-w-34.5 ${inRoom ? "" : "bg-sunk!"}`}
              onClick={() => toggle("sort")}
            >
              <span className="flex-1 text-left">{inRoom ? t("look.sort") : look.sort === "az" ? "A-Z" : "Z-A"}</span>
              <Icon name="up" className={`size-4 transition-transform ${open === "sort" ? "rotate-180" : ""}`} />
            </Button>
            {open === "sort" && (
              <>
                <div aria-hidden className="fixed inset-0 z-20" onClick={() => setOpen(undefined)} />
                <div role="menu" aria-label={t("look.sort")} className="absolute bottom-full left-0 z-21 mb-2 min-w-full animate-pop rounded-md bg-white p-1.25 shadow-pop">
                  {(["az", "za", "seat"] as const)
                    .filter((sort) => sort !== "seat" || !inRoom)
                    .map((sort) => (
                      <button
                        key={sort}
                        type="button"
                        role="menuitemradio"
                        aria-checked={look.sort === sort}
                        autoFocus={sort === "az"}
                        onClick={() => {
                          setLook({ sort });
                          setOpen(undefined);
                        }}
                        className={`flex h-10.5 w-full items-center gap-2.5 rounded-lg px-3 text-left text-base whitespace-nowrap hover:bg-sunk ${sort === "seat" ? "mt-1 border-t border-line" : ""}`}
                      >
                        <span className="flex-1">{sort === "seat" ? t("look.by_seat") : sort === "az" ? "A-Z" : "Z-A"}</span>
                        {look.sort === sort && <Icon name="check" className="size-4.5" />}
                      </button>
                    ))}
                </div>
              </>
            )}
          </div>
          <span role="group" aria-label={t("look.on_tile")} className="flex items-center gap-4">
            <Check label={t("tools.program")} on={look.app} onChange={(app) => setLook({ app })} />
            <Check label={t("look.site")} on={look.site} onChange={(site) => setLook({ site })} />
            <Check label={t("look.lens")} title={t("look.lens_help")} on={look.lens} onChange={(lens) => setLook({ lens })} />
          </span>
          <span className="ml-auto flex flex-wrap items-center gap-2">
            {troubled.length > 0 && (
              <Aside
                icon="warn"
                color="text-danger!"
                text={t("look.troubles", { count: troubled.length })}
                open={open === "trouble"}
                onToggle={() => toggle("trouble")}
              >
                <p className="mb-2 text-sm text-muted">{t("look.troubles_help")}</p>
                {troubled.map(({ pc, note }) => (
                  <button
                    key={pc.agent_pk}
                    type="button"
                    onClick={() => {
                      setOpen({ pk: pc.agent_pk, sheet: "notes" });
                      document.querySelector(`[data-pk="${pc.agent_pk}"]`)?.scrollIntoView({ block: "nearest" });
                    }}
                    className="flex w-full gap-2.5 border-t border-line px-1 py-2.25 text-left text-[0.9375rem] leading-snug hover:bg-ground"
                  >
                    <Icon name="warn" className={`size-5 ${note?.tone === "bad" ? "text-danger" : "text-warn"}`} />
                    <span className="min-w-0 break-words">
                      <strong>{pc.pc_name}:</strong> {note && t(`problem.${note.code}`)}
                    </span>
                  </button>
                ))}
              </Aside>
            )}
            {far > 0 && (
              <Aside
                icon="wifi"
                color="text-link!"
                text={t("look.far", { count: far })}
                open={open === "far"}
                onToggle={() => toggle("far")}
              >
                <p className="text-[0.9375rem]">{t("net.mode_banner")}</p>
              </Aside>
            )}
            {selected.length > 0 && (
              <Button kind="bare" small title={t("look.clear")} onClick={() => setSelection([])}>
                <span aria-live="polite">{t("room.selected", { count: selected.length })}</span>
                <Icon name="x" className="size-4.25" />
              </Button>
            )}
            <Button
              kind="secondary"
              small
              icon="check"
              title={t("look.all_help")}
              disabled={allChosen}
              onClick={() => setSelection(usable)}
            >
              {t("look.all")}
            </Button>
          </span>
        </div>
      </div>
    </main>
  );
}
