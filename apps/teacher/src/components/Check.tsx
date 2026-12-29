export function Check({ label, on, disabled, title, onChange }: {
  label: string;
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
        onChange={(e) => onChange(e.target.checked)}
      />
      <span className={disabled ? "text-muted" : ""}>{label}</span>
    </label>
  );
}
