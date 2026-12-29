import { useId } from "react";

/** One choice of a few that need a sentence each. */
export function Radios({ label, value, disabled, options, onChange }: {
  label: string;
  value: string;
  disabled?: boolean;
  options: { value: string; text: string }[];
  onChange: (value: string) => void;
}) {
  const name = useId();
  return (
    <div role="radiogroup" aria-label={label} className="flex flex-col gap-3">
      {options.map((o) => (
        <label key={o.value} className={`flex items-start gap-2.5 ${disabled ? "text-muted" : ""}`}>
          <input
            type="radio"
            name={name}
            className="mt-px shrink-0"
            checked={o.value === value}
            disabled={disabled}
            onChange={() => onChange(o.value)}
          />
          {o.text}
        </label>
      ))}
    </div>
  );
}
