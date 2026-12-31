import { Icon, t } from "@linor/ui-kit";

/**
 * A site is more than its address: without these domains it has no pictures or no sign-in when
 * only listed sites are open (V02C-05). A rule covers the subdomains too.
 */
const SITES = [
  {
    name: "Google Classroom",
    domains: [
      "classroom.google.com",
      "accounts.google.com",
      "docs.google.com",
      "drive.google.com",
      "gstatic.com",
      "googleapis.com",
      "googleusercontent.com",
    ],
  },
  {
    name: "YouTube",
    domains: ["youtube.com", "youtu.be", "ytimg.com", "googlevideo.com", "ggpht.com", "gstatic.com"],
  },
  { name: "Wikipedia", domains: ["wikipedia.org", "wikimedia.org"] },
  { name: "Scratch", domains: ["scratch.mit.edu"] },
] as const;

export function SiteSets({ disabled = false, onAdd }: {
  disabled?: boolean;
  onAdd: (domains: readonly string[]) => void;
}) {
  return (
    <div role="group" aria-label={t("sites.sets")} className="mt-3.5 text-[0.90625rem] text-muted">
      <p>{t("sites.sets_help")}</p>
      <p className="mt-1.5 flex flex-wrap gap-1.5">
        {SITES.map(({ name, domains }) => (
          <button
            key={name}
            type="button"
            disabled={disabled}
            title={domains.join(", ")}
            onClick={() => onAdd(domains)}
            className="flex h-9 items-center gap-1.5 rounded-md border-[1.5px] border-field bg-white px-2.5 text-[0.9375rem] font-bold text-ink hover:bg-sunk disabled:opacity-45"
          >
            <Icon name="plus" className="size-3.75" />
            {name}
          </button>
        ))}
      </p>
    </div>
  );
}
