import { useId } from "react";

/** One choice of a few that need a sentence each. */
export function Radios({ label, value, disabled, options, onChange }: {
  label: string;
  value: string;
  disabled?: boolean;
  options: { value: string; text: string; help?: string; disabled?: boolean }[];
  onChange: (value: string) => void;
}) {
  const name = useId();
  return (
    <div role="radiogroup" aria-label={label} className="flex flex-col gap-3">
      {options.map((o) => (
        <label key={o.value} className={`flex items-start gap-2.5 ${disabled || o.disabled ? "text-muted" : ""}`}>
          <input
            type="radio"
            name={name}
            className="mt-px shrink-0"
            checked={o.value === value}
            disabled={disabled || o.disabled}
            aria-label={o.text}
            onChange={() => onChange(o.value)}
          />
          <span>
            {o.text}
            {o.help !== undefined && <span className="mt-0.5 block text-sm text-muted">{o.help}</span>}
          </span>
        </label>
      ))}
    </div>
  );
}
