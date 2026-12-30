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
        className="pointer-events-none block h-5 w-9 rounded-full bg-[#eae7e2] ring-1 ring-inset ring-[rgba(48,43,36,0.08)] transition-all duration-200 peer-checked:bg-brand-accent peer-checked:ring-transparent peer-focus-visible:ring-2 peer-focus-visible:ring-ring/45 peer-focus-visible:ring-offset-2 peer-focus-visible:ring-offset-background dark:bg-[#322f2b] dark:ring-[rgba(255,248,240,0.10)]"
      />
      <span
        aria-hidden="true"
        className="pointer-events-none absolute left-[2px] top-[2px] size-4 rounded-full bg-[#fffdf9] shadow-[0_1px_3px_rgba(44,32,20,0.22),0_1px_1px_rgba(44,32,20,0.08)] transition-transform duration-200 ease-out peer-checked:translate-x-4"
      />
    </label>
  ),
);
Switch.displayName = "Switch";
