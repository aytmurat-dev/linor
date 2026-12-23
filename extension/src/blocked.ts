const LANGS = ["uz-Latn", "uz-Cyrl", "kaa", "ru"];

function reasonKey(reason: string): string {
  if (reason.startsWith("hard")) return "blocked.hard";
  if (reason.startsWith("lesson")) return "blocked.lesson";
  if (reason === "path") return "blocked.path";
  return "blocked.base";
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
  const put = (id: string, text: string | undefined) => {
    const element = document.getElementById(id) as HTMLElement;
    element.textContent = text ?? "";
    return element;
  };

  document.documentElement.lang = file;
  document.title = texts["blocked.title"] ?? "Linor";
  put("title", texts["blocked.title"]);
  put("host", host);
  put("reason", texts[reasonKey(reason)]);
  const button = put("request", texts["blocked.request"]) as HTMLButtonElement;
  const requested = put("requested", "");
  button.hidden = reason.startsWith("hard");
  button.onclick = async () => {
    button.disabled = true;
    const sent: unknown = await chrome.runtime.sendMessage({ t: "request_access", host });
    requested.textContent = texts[sent ? "blocked.requested" : "blocked.offline"] ?? "";
    requested.hidden = false;
    button.hidden = Boolean(sent);
    button.disabled = false;
  };
}

void show();
