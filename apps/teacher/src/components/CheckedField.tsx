import { TextField } from "@linor/ui-kit";
import { useState } from "react";

/**
 * Text field of a value with rules. Only correct values reach `onChange`; when the person
 * leaves the field, a wrong text gives way to the last correct value.
 */
export function CheckedField<T>({ label, hint, error, value, format, parse, onChange, className }: {
  label: string;
  hint?: string;
  error: string;
  value: T;
  format: (value: T) => string;
  /** `undefined` for a wrong text. */
  parse: (text: string) => T | undefined;
  onChange: (value: T) => void;
  className?: string;
}) {
  const [text, setText] = useState<string>();
  const wrong = text !== undefined && parse(text) === undefined;
  return (
    <TextField
      label={label}
      hint={hint}
      error={wrong ? error : undefined}
      className={className}
      value={text ?? format(value)}
      onChange={(next) => {
        setText(next);
        const parsed = parse(next);
        if (parsed !== undefined) onChange(parsed);
      }}
      onBlur={() => setText(undefined)}
    />
  );
}
