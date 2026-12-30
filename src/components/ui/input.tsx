import * as React from "react";
import { cn } from "@/lib/utils";

export const Input = React.forwardRef<HTMLInputElement, React.InputHTMLAttributes<HTMLInputElement>>(
  ({ className, type = "text", ...props }, ref) => (
    <input
      ref={ref}
      type={type}
      className={cn(
        "flex h-[34px] w-full rounded-lg border border-input bg-card px-3 py-1 text-[13px] text-foreground shadow-[0_1px_1px_rgba(0,0,0,0.02)] transition-all duration-150 placeholder:text-muted-foreground/55 hover:border-foreground/22 focus-visible:border-foreground/40 focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/18 disabled:cursor-not-allowed disabled:bg-muted/60 disabled:opacity-55 disabled:shadow-none dark:shadow-none",
        className,
      )}
      {...props}
    />
  ),
);
Input.displayName = "Input";
