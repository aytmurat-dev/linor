import { Button, Modal, t } from "@linor/ui-kit";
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
  return (
    <>
      <Modal
        title={t("students.pins_title")}
        onClose={onClose}
        footer={
          <>
            <Button kind="secondary" onClick={() => window.print()}>
              {t("students.print")}
            </Button>
            <Button onClick={onClose}>{t("common.ok")}</Button>
          </>
        }
      >
        <p role="note" className="mb-3 rounded-md bg-warn/10 p-3 text-warn">
          {t("students.pins_once")}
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
