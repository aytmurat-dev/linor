import type { ButtonHTMLAttributes } from "react";

const KINDS = {
  primary: "bg-accent text-white hover:bg-accent-strong",
  secondary: "border border-line bg-white hover:bg-ground",
  danger: "bg-danger text-white hover:brightness-90",
} as const;

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  kind?: keyof typeof KINDS;
}

export function Button({ kind = "primary", className = "", ...rest }: ButtonProps) {
  return (
    <button
      type="button"
      className={`rounded-md px-3.5 py-1.5 font-medium disabled:cursor-not-allowed disabled:opacity-45 ${KINDS[kind]} ${className}`}
      {...rest}
    />
  );
}
