import { Button, Modal, t } from "@linor/ui-kit";
import { useState } from "react";
import { createPortal } from "react-dom";
import type { PinCard } from "../api";

function PinTable({ cards }: { cards: PinCard[] }) {
  return (
    <table className="w-full">
      <thead>
        <tr className="text-left text-xs text-muted">
          <th className="py-1 pr-3 font-normal">{t("students.name")}</th>
          <th className="py-1 pr-3 font-normal">{t("students.class")}</th>
          <th className="py-1 font-normal">{t("students.pin")}</th>
        </tr>
      </thead>
      <tbody className="divide-y divide-line">
        {cards.map((c, i) => (
          <tr key={i}>
            <td className="py-1 pr-3">{c.name}</td>
            <td className="py-1 pr-3">{c.class}</td>
            <td className="py-1 font-mono text-base tracking-widest select-text">{c.pin}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** New PINs; they are not stored, so this is the only time they are seen (7.1.4). */
export function PinsModal({ cards, onClose }: { cards: PinCard[]; onClose: () => void }) {
  // Escape and a hurried click must not cost the whole school its PINs.
  const [closing, setClosing] = useState(false);
  return (
    <>
      <Modal
        title={t("students.pins_title")}
        onClose={() => setClosing(!closing)}
        footer={
          <>
            <Button kind="secondary" onClick={() => window.print()}>
              {t("students.print")}
            </Button>
            {closing ? (
              <Button kind="danger" onClick={onClose}>
                {t("students.pins_kept")}
              </Button>
            ) : (
              <Button onClick={() => setClosing(true)}>{t("common.close")}</Button>
            )}
          </>
        }
      >
        <p role={closing ? "alert" : "note"} className="mb-3 rounded-md bg-sun-soft p-3 text-warn">
          {t(closing ? "students.pins_ask" : "students.pins_once")}
        </p>
        <PinTable cards={cards} />
      </Modal>
      {createPortal(
        <div className="print-only">
          <PinTable cards={cards} />
        </div>,
        document.body,
      )}
    </>
  );
}
