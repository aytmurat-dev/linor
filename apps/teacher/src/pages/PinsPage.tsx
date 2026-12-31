import { Button, Mark, t } from "@linor/ui-kit";
import { useState } from "react";
import { createPortal } from "react-dom";
import type { PinCard } from "../api";
import { ConfirmModal } from "../components/ConfirmModal";
import { PageHead } from "../components/PageHead";
import { useStore } from "../store";

/** Cards to cut out; four in a row also on paper. */
function Cards({ cards }: { cards: PinCard[] }) {
  return (
    <ul className="grid grid-cols-4 border-t border-l border-dashed border-ink max-md:grid-cols-2 print:grid-cols-4">
      {cards.map((c, i) => (
        <li key={i} className="break-inside-avoid border-r border-b border-dashed border-ink px-5 py-4">
          <span className="flex items-center gap-2 text-[0.9375rem]">
            <Mark className="size-4" /> {c.class}
          </span>
          <strong className="mt-1.5 block break-words">{c.name}</strong>
          <span className="mt-1 block font-tall text-5xl leading-none font-extrabold tracking-wider select-text">{c.pin}</span>
        </li>
      ))}
    </ul>
  );
}

/** New PINs; they are not stored, so this is the only time they are seen (7.1.4). */
export function PinsPage({ cards }: { cards: PinCard[] }) {
  const [asks, setAsks] = useState(false);
  const cls = cards[0]?.class ?? "";
  const one = cards.every((c) => c.class === cls);
  return (
    <>
      <PageHead title={one ? t("students.pins_class", { class: cls }) : t("students.pins_title")} help={t("students.pins_once")}>
        <div className="flex gap-2">
          <Button icon="print" onClick={() => window.print()}>
            {t("students.print")}
          </Button>
          <Button kind="secondary" icon="check" onClick={() => setAsks(true)}>
            {t("students.pins_kept")}
          </Button>
        </div>
      </PageHead>
      <Cards cards={cards} />
      {asks && (
        <ConfirmModal
          title={t("students.pins_sure")}
          action={t("students.pins_kept")}
          stay={t("students.pins_back")}
          onConfirm={() => useStore.setState({ pins: null })}
          onClose={() => setAsks(false)}
        >
          <p>{t("students.pins_sure_text")}</p>
        </ConfirmModal>
      )}
      <p className="mt-3 text-muted">{t("students.pins_cut")}</p>
      {createPortal(
        <div className="print-only">
          <Cards cards={cards} />
        </div>,
        document.body,
      )}
    </>
  );
}
