import * as React from "react";
import { cn } from "@/lib/utils";

export interface SwitchProps
  extends Omit<React.InputHTMLAttributes<HTMLInputElement>, "type" | "onChange"> {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
}

/**
 * Compact 36x20px macOS-inspired desktop switch backed by a native checkbox input.
 */
export const Switch = React.forwardRef<HTMLInputElement, SwitchProps>(
  ({ className, checked, onCheckedChange, disabled, title, ...props }, ref) => (
    <label
      className={cn(
        "settings-switch group relative inline-flex h-5 w-9 shrink-0 items-center",
        disabled ? "cursor-not-allowed opacity-50" : "cursor-pointer",
        className,
      )}
      title={title}
    >
      <input
        ref={ref}
        type="checkbox"
        autoComplete="off"
        className="peer sr-only"
        checked={checked}
        disabled={disabled}
        onChange={(event) => onCheckedChange(event.target.checked)}
        {...props}
      />
      <span
        aria-hidden="true"
        className="pointer-events-none block h-5 w-9 rounded-full bg-[#e6e2dc] shadow-[inset_0_1px_2px_rgba(40,32,24,0.12)] ring-1 ring-inset ring-[rgba(48,43,36,0.09)] transition-[background-color,box-shadow] duration-200 ease-[var(--ease-tactile)] group-hover:bg-[#ddd8d0] peer-checked:bg-brand-accent peer-checked:shadow-[inset_0_1px_1px_rgba(0,0,0,0.10)] peer-checked:ring-transparent peer-checked:group-hover:brightness-[1.04] peer-focus-visible:ring-2 peer-focus-visible:ring-ring/45 peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-background dark:bg-[#322f2b] dark:shadow-[inset_0_1px_2px_rgba(0,0,0,0.35)] dark:ring-[rgba(255,248,240,0.11)] dark:group-hover:bg-[#3c3833]"
      />
      <span
        aria-hidden="true"
        className="pointer-events-none absolute left-[2px] top-[2px] h-4 w-4 rounded-full bg-[#fffdf9] shadow-[0_1.5px_3px_rgba(44,32,20,0.24),0_0.5px_1px_rgba(44,32,20,0.12)] transition-[transform,width] duration-200 ease-[var(--ease-tactile)] group-active:w-[19px] peer-checked:translate-x-4 peer-checked:group-active:translate-x-[13px] peer-disabled:group-active:w-4 peer-disabled:peer-checked:group-active:translate-x-4"
      />
    </label>
  ),
);
Switch.displayName = "Switch";
