import { Icon, type IconName } from "./Icon";

/** One choice of a few that are all in sight. */
export function Segments<T extends string | number>({ label, value, options, disabled, onChange }: {
  label: string;
  value: T | undefined;
  options: { value: T; text: string; icon?: IconName; disabled?: boolean }[];
  disabled?: boolean;
  onChange: (value: T) => void;
}) {
  return (
    <div role="group" aria-label={label} className="inline-flex flex-wrap rounded-md bg-sunk p-0.5">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          aria-pressed={o.value === value}
          disabled={disabled === true || o.disabled === true}
          onClick={() => onChange(o.value)}
          className="flex min-h-9 items-center gap-2 rounded-lg px-3 text-[0.9375rem] font-bold transition-colors hover:bg-ink/8 disabled:pointer-events-none disabled:opacity-45 aria-pressed:bg-accent aria-pressed:text-white"
        >
          {o.icon && <Icon name={o.icon} className="size-4.5" />}
          {o.text}
        </button>
      ))}
    </div>
  );
}
