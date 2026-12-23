export function Check({ label, on, disabled, title, onChange }: {
  label: string;
  on: boolean;
  disabled?: boolean;
  title?: string;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="flex items-center gap-2" title={title}>
      <input
        type="checkbox"
        checked={on}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span className={disabled ? "text-muted" : ""}>{label}</span>
    </label>
  );
}
