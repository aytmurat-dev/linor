import { useEffect, useRef } from "react";
import * as api from "./api";

const SETTLE_MS = 200;

/**
 * Tells the backend which cards are on the screen (6.5.2). `pks` are the cards of the page in
 * the element of the returned reference; every card has `data-pk`. Another `view` draws the
 * cards anew.
 */
export function useVisibleCards(pks: string[], view: string) {
  const root = useRef<HTMLDivElement>(null);
  const key = pks.join(" ");
  useEffect(() => {
    if (!root.current || typeof IntersectionObserver === "undefined") return;
    const visible = new Set<string>();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const send = (list: string[]) => void api.thumbsVisible(list).catch(() => undefined);
    const observer = new IntersectionObserver(
      (entries) => {
        for (const { target, isIntersecting } of entries) {
          const pk = (target as HTMLElement).dataset["pk"] ?? "";
          if (isIntersecting) visible.add(pk);
          else visible.delete(pk);
        }
        clearTimeout(timer);
        timer = setTimeout(() => send([...visible]), SETTLE_MS);
      },
      { root: root.current },
    );
    root.current.querySelectorAll("[data-pk]").forEach((card) => observer.observe(card));
    return () => {
      clearTimeout(timer);
      observer.disconnect();
      send([]);
    };
  }, [key, view]);
  return root;
}
