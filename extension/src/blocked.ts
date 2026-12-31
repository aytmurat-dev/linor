const LANGS = ["uz-Latn", "uz-Cyrl", "kaa", "ru"];
/** The icons of the buttons, as in `packages/ui-kit`. */
const ICONS = {
  hand: "M8 13V5.5a1.5 1.5 0 0 1 3 0V11V4a1.5 1.5 0 0 1 3 0v7V6a1.5 1.5 0 0 1 3 0v8a6 6 0 0 1-6 6c-3 0-4.5-1.5-6-4l-1.5-3a1.5 1.5 0 0 1 2.5-1.5z",
  back: "M20 12H5M11 6l-6 6 6 6",
  refresh: "M20 12a8 8 0 1 1-2.5-5.8M20 3v5h-5",
};
const SVG = "http://www.w3.org/2000/svg";

function reasonKey(reason: string): string {
  if (reason.startsWith("hard")) return "blocked.hard";
  if (reason.startsWith("lesson")) return "blocked.lesson";
  if (reason.startsWith("path:")) return "blocked.path";
  return "blocked.base";
}

/** The template with its values; the first `{{…}}` is bold. */
function filled(template: string, values: Record<string, string>): Node[] {
  let bold = false;
  return template.split(/(\{\{\w+\}\})/).map((part) => {
    const value = values[part.slice(2, -2)];
    if (!part.startsWith("{{") || value === undefined) return document.createTextNode(part);
    const element = document.createElement(bold ? "span" : "b");
    bold = true;
    element.textContent = value;
    return element;
  });
}

function icon(name: keyof typeof ICONS): SVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", ICONS[name]);
  svg.append(path);
  return svg;
}

export async function show(): Promise<void> {
  const query = new URLSearchParams(location.search);
  const host = query.get("h") ?? "";
  const reason = query.get("r") ?? "";
  const { lang } = await chrome.storage.session.get("lang");
  const file = LANGS.find((l) => l === lang) ?? "uz-Latn";
  const texts: Record<string, string> = await (
    await fetch(chrome.runtime.getURL(`locales/${file}.json`))
  ).json();
  const text = (key: string) => texts[`blocked.${key}`] ?? "";
  const get = (id: string) => document.getElementById(id) as HTMLElement;
  const put = (name: string, picture: keyof typeof ICONS, key: string) => {
    const button = get(name) as HTMLButtonElement;
    button.replaceChildren(icon(picture), text(key));
    return button;
  };

  document.documentElement.lang = file;
  document.title = text("title") || "Linor";
  get("title").textContent = text("title");
  const says = get("reason");
  const buttons = get("buttons");
  says.replaceChildren(...filled(texts[reasonKey(reason)] ?? "", { host, path: reason.slice("path:".length) }));
  const request = put("request", "hand", "request");
  const back = put("back", "back", "back");
  const retry = put("retry", "refresh", "retry");
  // In a frame of a site the student could press the button without seeing it.
  if (window.top !== window) return;
  const hard = reason.startsWith("hard");
  request.hidden = hard;
  back.hidden = false;
  back.className = hard ? "" : "second";

  back.onclick = () => void chrome.runtime.sendMessage({ t: "back" });
  retry.onclick = async () => {
    retry.disabled = true;
    const open: unknown = await chrome.runtime.sendMessage({ t: "retry" });
    retry.disabled = false;
    if (open) return;
    says.textContent = text("still");
    buttons.className = "";
    back.hidden = false;
  };
  request.onclick = async () => {
    request.disabled = true;
    const sent: unknown = await chrome.runtime.sendMessage({ t: "request_access", host });
    request.disabled = false;
    if (sent) {
      says.textContent = text("requested");
      buttons.className = "sent";
      request.hidden = back.hidden = true;
      retry.hidden = false;
      retry.focus();
    } else {
      const lead = document.createElement("b");
      lead.textContent = text("offline");
      says.replaceChildren(lead, ` ${text("offline_text")}`);
      put("request", "refresh", "again");
    }
  };
}

void show();
