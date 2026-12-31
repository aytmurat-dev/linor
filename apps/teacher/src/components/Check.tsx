export function Check({ label, name, help, on, disabled, title, onChange }: {
  label: string;
  /** For those who do not see what is around it. */
  name?: string;
  /** What it does, under the label. */
  help?: string;
  on: boolean;
  disabled?: boolean;
  title?: string;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="flex items-start gap-2.5" title={title}>
      <input
        type="checkbox"
        className="mt-px shrink-0"
        checked={on}
        disabled={disabled}
        aria-label={name ?? label}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span className={disabled ? "text-muted" : ""}>
        {label}
        {help !== undefined && <span className="mt-0.5 block max-w-prose text-sm text-muted">{help}</span>}
      </span>
    </label>
  );
}
