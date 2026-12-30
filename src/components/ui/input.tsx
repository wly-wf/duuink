import * as React from "react";
import { cn } from "@/lib/utils";

export const Input = React.forwardRef<HTMLInputElement, React.InputHTMLAttributes<HTMLInputElement>>(
  ({ className, type = "text", ...props }, ref) => (
    <input
      ref={ref}
      type={type}
      className={cn(
        "flex h-[34px] w-full rounded-lg border border-input bg-card px-3 py-1 text-[13px] text-foreground shadow-[var(--shadow-input-inset)] transition-[color,background-color,border-color,box-shadow] duration-150 placeholder:text-muted-foreground/55 hover:border-border-strong focus-visible:border-foreground/40 focus-visible:bg-card focus-visible:outline-none focus-visible:shadow-none focus-visible:ring-[3px] focus-visible:ring-ring/24 disabled:cursor-not-allowed disabled:bg-muted/60 disabled:opacity-55 disabled:shadow-none",
        className,
      )}
      {...props}
    />
  ),
);
Input.displayName = "Input";
