import { useId, type InputHTMLAttributes } from "react";

export interface TextFieldProps extends Omit<InputHTMLAttributes<HTMLInputElement>, "onChange"> {
  label: string;
  value: string;
  onChange: (value: string) => void;
  hint?: string;
  error?: string;
}

export function TextField({ label, onChange, hint, error, className = "", ...rest }: TextFieldProps) {
  const id = useId();
  const note = error ?? hint;
  return (
    <div className={className}>
      <label htmlFor={id} className="mb-1.5 block text-[0.9375rem] font-semibold">
        {label}
      </label>
      <input
        id={id}
        aria-invalid={error !== undefined}
        aria-describedby={note === undefined ? undefined : `${id}-note`}
        className="h-11 w-full rounded-md border-[1.5px] border-field bg-white px-3 aria-invalid:border-danger read-only:bg-ground disabled:bg-ground disabled:text-muted"
        onChange={(e) => onChange(e.target.value)}
        {...rest}
      />
      {note !== undefined && (
        <p id={`${id}-note`} className={`mt-1.5 text-xs ${error === undefined ? "text-muted" : "font-semibold text-danger"}`}>
          {note}
        </p>
      )}
    </div>
  );
}
