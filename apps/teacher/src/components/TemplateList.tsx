import { Button, Icon, t } from "@linor/ui-kit";
import { useEffect, useState } from "react";
import * as api from "../api";
import { useStore } from "../store";
import { ConfirmModal } from "./ConfirmModal";
import { FailedLayers, layerTexts, type Act } from "./LessonParts";

/** The rules of the lesson where the computers are on the internet: only saved ones (6.3.7). */
export function TemplateList({ snapshot, act }: { snapshot: api.RoomSnapshot; act: Act }) {
  const run = useStore((s) => s.run);
  const [templates, setTemplates] = useState<api.SavedTemplate[]>();
  const [replacing, setReplacing] = useState<api.SavedTemplate>();
  useEffect(() => void run(async () => setTemplates(await api.templateList())), [run]);
  const { layer, lesson, pcs } = snapshot;
  const mine = lesson?.mine === true;
  // What was typed by hand is nowhere else.
  const byHand = layer !== null && layer.template_id === null;
  const apply = (id: string) => {
    setReplacing(undefined);
    useStore.setState({ keptSites: null });
    void act(() => api.templateApply(id));
  };
  const parts = [...new Set(pcs.flatMap((pc) => pc.partial))];
  return (
    <div className="max-w-245">
      {templates?.length === 0 && <p className="text-muted">{t("template.none")}</p>}
      <ul aria-label={t("template.title")} className="border-line not-empty:border-b">
        {templates?.map((x) => {
          const on = layer?.template_id === x.template_id;
          return (
            <li
              key={x.template_id}
              className={`flex min-h-21.5 flex-wrap items-center gap-x-6 gap-y-2.5 border-t border-line px-5 py-3.5 transition-colors ${on ? "bg-ok-soft" : ""}`}
            >
              <span className="min-w-0 flex-1 basis-85">
                <strong className="block text-xl break-words">{x.name}</strong>
                <span className="break-words text-muted">{layerTexts(x.layer).map(([, text]) => text).join(". ")}</span>
              </span>
              {on ? (
                <span className="flex items-center gap-3.5">
                  <span role="status" className="flex items-center gap-1.75 font-extrabold text-ok">
                    <Icon name="check" className="size-5 stroke-3" />
                    {t("template.on")}
                  </span>
                  <Button kind="secondary" aria-label={`${t("template.stop")}: ${x.name}`} disabled={!mine} onClick={() => void act(api.layerClear)}>
                    {t("template.stop")}
                  </Button>
                </span>
              ) : (
                <Button
                  aria-label={`${t("template.start")}: ${x.name}`}
                  disabled={!mine}
                  onClick={() => (byHand ? setReplacing(x) : apply(x.template_id))}
                >
                  {t("template.start")}
                </Button>
              )}
            </li>
          );
        })}
      </ul>
      <FailedLayers pcs={pcs} />
      {parts.length > 0 && (
        <section role="alert" className="mt-10">
          <h2 className="mb-1 text-xl leading-tight font-extrabold">{t("template.refused")}</h2>
          <p className="mb-2.5 text-muted">{t("template.refused_help")}</p>
          <ul>
            {parts.map((part) => (
              <li key={part} className="flex min-h-12 items-center gap-3 border-t border-line font-semibold">
                <Icon name={part === "dev_mode" ? "apps" : "ban"} />
                <span className="min-w-0 break-words">
                  {t(`layer.part_${part}`)}: {pcs.filter((pc) => pc.partial.includes(part)).map((pc) => pc.pc_name).join(", ")}
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {replacing && (
        <ConfirmModal
          title={`${t("template.start")}: ${replacing.name}`}
          action={t("template.start")}
          onConfirm={() => apply(replacing.template_id)}
          onClose={() => setReplacing(undefined)}
        >
          <p>{t("template.replace_confirm")}</p>
        </ConfirmModal>
      )}
    </div>
  );
}
