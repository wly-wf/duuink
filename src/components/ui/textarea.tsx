import * as React from "react";
import { cn } from "@/lib/utils";

export const Textarea = React.forwardRef<
  HTMLTextAreaElement,
  React.TextareaHTMLAttributes<HTMLTextAreaElement>
>(({ className, ...props }, ref) => (
  <textarea
    ref={ref}
    className={cn(
      "flex w-full resize-none rounded-lg border border-input bg-card px-3 py-2 text-[13px] text-foreground shadow-[0_1px_1px_rgba(0,0,0,0.02)] transition-all duration-150 placeholder:text-muted-foreground/55 hover:border-foreground/22 focus-visible:border-foreground/40 focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-ring/18 disabled:cursor-not-allowed disabled:bg-muted/60 disabled:opacity-55 disabled:shadow-none dark:shadow-none",
      className,
    )}
    {...props}
  />
));
Textarea.displayName = "Textarea";
