import type { ButtonHTMLAttributes } from "react";
import { Icon, type IconName } from "./Icon";

const KINDS = {
  primary: "bg-accent text-white hover:bg-accent-strong",
  secondary: "border-[1.5px] border-field bg-white text-ink hover:bg-sunk",
  bare: "text-ink hover:bg-sunk",
  danger: "bg-danger text-white hover:bg-danger-strong",
  dangerLine: "border-[1.5px] border-danger bg-white text-danger hover:bg-danger-soft",
  /** On a coloured ground: takes the colour of the text there. */
  on: "border-[1.5px] border-current hover:bg-current/15",
} as const;

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  kind?: keyof typeof KINDS;
  icon?: IconName;
  small?: boolean;
}

export function Button({ kind = "primary", icon, small = false, className = "", children, ...rest }: ButtonProps) {
  return (
    <button
      type="button"
      className={`inline-flex items-center justify-center gap-2 rounded-md font-bold transition-colors duration-100 active:translate-y-px disabled:pointer-events-none disabled:opacity-45 ${small ? "min-h-10 px-3 text-[0.9375rem]" : "min-h-11 px-4"} ${KINDS[kind]} ${className}`}
      {...rest}
    >
      {icon && <Icon name={icon} />}
      {children}
    </button>
  );
}

/** A button that is only a picture; `label` is said and shown on the mouse. */
export function IconButton({ icon, label, className = "", ...rest }: { icon: IconName; label: string } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={`inline-flex size-10 shrink-0 items-center justify-center rounded-md hover:bg-current/10 disabled:pointer-events-none disabled:opacity-45 ${className}`}
      {...rest}
    >
      <Icon name={icon} />
    </button>
  );
}
